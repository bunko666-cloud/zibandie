use crate::error::{ZbdError, ZbdResult};
use crate::fixed::Fixed;
use crate::model::{
    AllocatedOutput, BomEdge, BomPcfResult, CoProductOutput, HotspotEntry, NodeCarbonFactor,
    NodePcfResult, PcfAllocationResult, PcfContributor, PcfHotspotsResult,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Default Taiwan electricity grid factor (kgCO2e/kWh, 2024 MOEA official 0.494)
/// used when process_kwh > 0 and grid_ef is omitted.
const DEFAULT_TW_GRID_EF: &str = "0.494";

/// Multi-level BOM cradle-to-gate Product Carbon Footprint (ISO 14067).
/// Fully compatible with kuanwei (#23) BOM DAG edges (parent, child, qty, scrap_rate).
pub fn bom_pcf(bom: &[BomEdge], factors: &[NodeCarbonFactor]) -> ZbdResult<BomPcfResult> {
    let mut nodes: BTreeSet<String> = BTreeSet::new();
    let mut children_of: BTreeMap<String, Vec<(String, Fixed)>> = BTreeMap::new();
    let mut parents_of: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut out_degree: BTreeMap<String, usize> = BTreeMap::new();

    for edge in bom {
        if edge.parent.trim().is_empty() || edge.child.trim().is_empty() {
            return Err(ZbdError::new("BOM parent and child item IDs cannot be empty"));
        }
        if edge.parent == edge.child {
            return Err(ZbdError::new(format!(
                "BOM self-cycle detected on item '{}'",
                edge.parent
            )));
        }
        if edge.qty.is_negative() || edge.qty.is_zero() {
            return Err(ZbdError::new(format!(
                "BOM edge '{} -> {}' qty must be strictly positive",
                edge.parent, edge.child
            )));
        }
        if edge.scrap_rate.is_negative() || edge.scrap_rate >= Fixed::ONE {
            return Err(ZbdError::new(format!(
                "BOM edge '{} -> {}' scrap_rate must be in [0, 1)",
                edge.parent, edge.child
            )));
        }

        let yield_factor = Fixed::ONE.checked_sub(edge.scrap_rate)?;
        let eff_qty = edge.qty.checked_div(yield_factor)?;

        nodes.insert(edge.parent.clone());
        nodes.insert(edge.child.clone());
        children_of
            .entry(edge.parent.clone())
            .or_default()
            .push((edge.child.clone(), eff_qty));
        parents_of
            .entry(edge.child.clone())
            .or_default()
            .push(edge.parent.clone());
        *out_degree.entry(edge.parent.clone()).or_insert(0) += 1;
        out_degree.entry(edge.child.clone()).or_insert(0);
    }

    let mut factor_map: BTreeMap<String, &NodeCarbonFactor> = BTreeMap::new();
    for f in factors {
        if f.item.trim().is_empty() {
            return Err(ZbdError::new("factor item ID cannot be empty"));
        }
        if f.material_ef.is_negative()
            || f.process_kwh.is_negative()
            || f.process_co2e.is_negative()
        {
            return Err(ZbdError::new(format!(
                "negative carbon factor for item '{}'",
                f.item
            )));
        }
        if let Some(g) = f.grid_ef {
            if g.is_negative() {
                return Err(ZbdError::new(format!(
                    "negative grid_ef for item '{}'",
                    f.item
                )));
            }
        }
        nodes.insert(f.item.clone());
        out_degree.entry(f.item.clone()).or_insert(0);
        factor_map.insert(f.item.clone(), f);
    }

    if nodes.is_empty() {
        return Err(ZbdError::new("BOM and factors cannot both be empty"));
    }

    // Bottom-up topological sort (leaves first: out_degree == 0).
    let mut queue: VecDeque<String> = VecDeque::new();
    for (n, &deg) in &out_degree {
        if deg == 0 {
            queue.push_back(n.clone());
        }
    }

    let mut topo_order: Vec<String> = Vec::with_capacity(nodes.len());
    while let Some(u) = queue.pop_front() {
        topo_order.push(u.clone());
        if let Some(parents) = parents_of.get(&u) {
            for p in parents {
                if let Some(d) = out_degree.get_mut(p) {
                    *d -= 1;
                    if *d == 0 {
                        queue.push_back(p.clone());
                    }
                }
            }
        }
    }

    if topo_order.len() != nodes.len() {
        return Err(ZbdError::new("cycle detected in BOM graph"));
    }

    let default_grid_ef = Fixed::parse_str(DEFAULT_TW_GRID_EF)?;
    let mut results: BTreeMap<String, NodePcfResult> = BTreeMap::new();
    let mut max_depth: u32 = 0;

    for item in topo_order {
        let (dir_mat, dir_ene, dir_proc) = if let Some(f) = factor_map.get(&item) {
            let g_ef = f.grid_ef.unwrap_or(default_grid_ef);
            let ene = f.process_kwh.checked_mul(g_ef)?;
            (f.material_ef, ene, f.process_co2e)
        } else {
            (Fixed::ZERO, Fixed::ZERO, Fixed::ZERO)
        };

        let mut contrib_map: BTreeMap<(String, String), Fixed> = BTreeMap::new();
        if !dir_mat.is_zero() {
            contrib_map.insert((item.clone(), "material".to_string()), dir_mat);
        }
        if !dir_ene.is_zero() {
            contrib_map.insert((item.clone(), "energy".to_string()), dir_ene);
        }
        if !dir_proc.is_zero() {
            contrib_map.insert((item.clone(), "process".to_string()), dir_proc);
        }

        let mut rolled_child = Fixed::ZERO;
        let mut depth: u32 = 0;
        if let Some(kids) = children_of.get(&item) {
            for (child_id, eff_qty) in kids {
                let child_res = results
                    .get(child_id)
                    .ok_or_else(|| ZbdError::new("internal topological ordering error"))?;
                depth = depth.max(child_res.depth + 1);
                let child_contrib = eff_qty.checked_mul(child_res.unit_pcf_kg_co2e)?;
                rolled_child = rolled_child.checked_add(child_contrib)?;

                for c in &child_res.contributors {
                    let scaled = eff_qty.checked_mul(c.kg_co2e)?;
                    let entry = contrib_map
                        .entry((c.item.clone(), c.source_type.clone()))
                        .or_insert(Fixed::ZERO);
                    *entry = entry.checked_add(scaled)?;
                }
            }
        }

        max_depth = max_depth.max(depth);
        let unit_pcf = dir_mat
            .checked_add(dir_ene)?
            .checked_add(dir_proc)?
            .checked_add(rolled_child)?;

        let mut contributors: Vec<PcfContributor> = contrib_map
            .into_iter()
            .map(|((it, st), kg)| PcfContributor {
                item: it,
                source_type: st,
                kg_co2e: kg,
            })
            .collect();
        contributors.sort_by(|a, b| {
            b.kg_co2e
                .cmp(&a.kg_co2e)
                .then_with(|| a.item.cmp(&b.item))
                .then_with(|| a.source_type.cmp(&b.source_type))
        });

        results.insert(
            item.clone(),
            NodePcfResult {
                item,
                depth,
                direct_material_co2e: dir_mat,
                direct_energy_co2e: dir_ene,
                direct_process_co2e: dir_proc,
                rolled_child_co2e: rolled_child,
                unit_pcf_kg_co2e: unit_pcf,
                contributors,
            },
        );
    }

    let roots: Vec<String> = nodes
        .into_iter()
        .filter(|n| !parents_of.contains_key(n))
        .collect();

    Ok(BomPcfResult {
        roots,
        max_depth,
        items: results,
    })
}

/// ISO 14067 co-product / by-product allocation using exact largest-remainder reconciliation.
pub fn pcf_allocate(
    total_co2e: Fixed,
    outputs: &[CoProductOutput],
    method: &str,
) -> ZbdResult<PcfAllocationResult> {
    if total_co2e.is_negative() {
        return Err(ZbdError::new("total_co2e cannot be negative"));
    }
    if outputs.is_empty() {
        return Err(ZbdError::new("outputs cannot be empty"));
    }
    let m = method.trim().to_ascii_lowercase();
    if m != "mass" && m != "economic" {
        return Err(ZbdError::new(format!(
            "invalid allocation method '{}' (expected 'mass' or 'economic')",
            method
        )));
    }

    let mut drivers: Vec<Fixed> = Vec::with_capacity(outputs.len());
    let mut sum_driver = Fixed::ZERO;
    for o in outputs {
        if o.product.trim().is_empty() {
            return Err(ZbdError::new("output product name cannot be empty"));
        }
        let d = if m == "mass" {
            o.mass_kg
        } else {
            o.economic_value
        };
        if d.is_negative() {
            return Err(ZbdError::new(format!(
                "negative allocation driver for product '{}'",
                o.product
            )));
        }
        drivers.push(d);
        sum_driver = sum_driver.checked_add(d)?;
    }

    if sum_driver.is_zero() {
        return Err(ZbdError::new(
            "sum of allocation drivers must be strictly positive",
        ));
    }

    let total_raw = total_co2e.raw();
    let denom = sum_driver.raw();
    let mut floors: Vec<i128> = Vec::with_capacity(outputs.len());
    let mut remainders: Vec<(usize, i128)> = Vec::with_capacity(outputs.len());
    let mut floor_sum: i128 = 0;

    for (idx, d) in drivers.iter().enumerate() {
        let num = total_raw
            .checked_mul(d.raw())
            .ok_or_else(|| ZbdError::new("allocation overflow"))?;
        let q = num / denom;
        let r = num % denom;
        floors.push(q);
        remainders.push((idx, r));
        floor_sum += q;
    }

    let mut deficit = total_raw - floor_sum;
    remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for &(idx, _) in &remainders {
        if deficit <= 0 {
            break;
        }
        floors[idx] += 1;
        deficit -= 1;
    }

    let mut allocations = Vec::with_capacity(outputs.len());
    let mut allocated_sum = Fixed::ZERO;
    for (idx, o) in outputs.iter().enumerate() {
        let alloc = Fixed::from_scaled(floors[idx]);
        allocated_sum = allocated_sum.checked_add(alloc)?;
        let share_pct = drivers[idx]
            .checked_mul(Fixed::HUNDRED)?
            .checked_div(sum_driver)?
            .round_dp(4);
        let unit_per_kg = if o.mass_kg > Fixed::ZERO {
            Some(alloc.checked_div(o.mass_kg)?.round_dp(6))
        } else {
            None
        };
        allocations.push(AllocatedOutput {
            product: o.product.clone(),
            driver_value: drivers[idx],
            share_pct,
            allocated_co2e: alloc,
            unit_co2e_per_kg: unit_per_kg,
        });
    }

    let residual = total_co2e.checked_sub(allocated_sum)?;
    Ok(PcfAllocationResult {
        method: m,
        total_co2e,
        allocations,
        allocated_sum,
        residual,
    })
}

/// Rank top-N emission hotspots from a zbd_bom_pcf result with cumulative Pareto %.
pub fn pcf_hotspots(pcf: &BomPcfResult, top_n: usize) -> ZbdResult<PcfHotspotsResult> {
    if top_n == 0 {
        return Err(ZbdError::new("top_n must be greater than zero"));
    }
    let root_id = pcf
        .roots
        .first()
        .ok_or_else(|| ZbdError::new("PCF result contains no root item"))?;
    let root = pcf
        .items
        .get(root_id)
        .ok_or_else(|| ZbdError::new(format!("root item '{}' missing from items", root_id)))?;

    let total = root.unit_pcf_kg_co2e;
    let mut sorted = root.contributors.clone();
    sorted.sort_by(|a, b| {
        b.kg_co2e
            .cmp(&a.kg_co2e)
            .then_with(|| a.item.cmp(&b.item))
            .then_with(|| a.source_type.cmp(&b.source_type))
    });

    let mut hotspots = Vec::new();
    let mut cum_kg = Fixed::ZERO;
    for (idx, c) in sorted.iter().take(top_n).enumerate() {
        cum_kg = cum_kg.checked_add(c.kg_co2e)?;
        let share_pct = if total.is_zero() {
            Fixed::ZERO
        } else {
            c.kg_co2e
                .checked_mul(Fixed::HUNDRED)?
                .checked_div(total)?
                .round_dp(4)
        };
        let cumulative_pct = if total.is_zero() {
            Fixed::ZERO
        } else {
            cum_kg
                .checked_mul(Fixed::HUNDRED)?
                .checked_div(total)?
                .round_dp(4)
        };
        hotspots.push(HotspotEntry {
            rank: idx + 1,
            item: c.item.clone(),
            source_type: c.source_type.clone(),
            kg_co2e: c.kg_co2e,
            share_pct,
            cumulative_pct,
        });
    }

    let others_kg = total.checked_sub(cum_kg)?.max(Fixed::ZERO);
    let others_share_pct = if total.is_zero() {
        Fixed::ZERO
    } else {
        others_kg
            .checked_mul(Fixed::HUNDRED)?
            .checked_div(total)?
            .round_dp(4)
    };

    Ok(PcfHotspotsResult {
        root_item: root_id.clone(),
        total_pcf_kg_co2e: total,
        top_n,
        hotspots,
        others_kg_co2e: others_kg,
        others_share_pct,
    })
}
