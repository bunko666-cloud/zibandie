use crate::error::{ZbdError, ZbdResult};
use crate::fixed::Fixed;
use crate::model::{
    InventoryReconciliation, OrgInventoryInput, OrgInventoryResult, Scope1Activity, Scope1Result,
    Scope1SourceResult, Scope2DualResult, Scope2Input, Scope3CategorySummary, Scope3Item,
    Scope3ItemResult, Scope3Result,
};
use std::collections::BTreeMap;

/// IPCC AR6 GWP100 lookup table (exact i128 Fixed values).
pub fn lookup_ar6_gwp100(gas: &str) -> ZbdResult<(&'static str, Fixed)> {
    let norm = gas.trim().to_ascii_uppercase().replace('-', "");
    match norm.as_str() {
        "CO2" => Ok(("CO2", Fixed::from_int(1))),
        "CH4" | "CH4_FOSSIL" => Ok(("CH4_FOSSIL", Fixed::parse_str("29.8")?)),
        "CH4_BIOGENIC" => Ok(("CH4_BIOGENIC", Fixed::from_int(27))),
        "N2O" => Ok(("N2O", Fixed::from_int(273))),
        "SF6" => Ok(("SF6", Fixed::from_int(24300))),
        "HFC134A" | "R134A" => Ok(("HFC134A", Fixed::from_int(1530))),
        "R410A" => Ok(("R410A", Fixed::from_int(2256))),
        "NF3" => Ok(("NF3", Fixed::from_int(17400))),
        _ => Err(ZbdError::new(format!(
            "unknown GHG gas '{}' (supported AR6 GWP100: CO2, CH4_FOSSIL, CH4_BIOGENIC, N2O, SF6, HFC134A, R410A, NF3)",
            gas
        ))),
    }
}

/// Convert gas mass in kg to kgCO2e using IPCC AR6 GWP100.
pub fn gwp100(gas: &str, mass_kg: Fixed) -> ZbdResult<Fixed> {
    if mass_kg.is_negative() {
        return Err(ZbdError::new("mass_kg cannot be negative"));
    }
    let (_, factor) = lookup_ar6_gwp100(gas)?;
    mass_kg.checked_mul(factor)
}

pub fn scope1_calc(activities: &[Scope1Activity]) -> ZbdResult<Scope1Result> {
    let mut sources = Vec::with_capacity(activities.len());
    let mut by_category: BTreeMap<String, Fixed> = BTreeMap::new();
    let mut by_gas: BTreeMap<String, Fixed> = BTreeMap::new();
    let mut total_kg = Fixed::ZERO;

    for act in activities {
        if act.source_id.trim().is_empty() {
            return Err(ZbdError::new("scope1 source_id cannot be empty"));
        }
        let cat = act.category.trim().to_ascii_lowercase();
        if !matches!(cat.as_str(), "stationary" | "mobile" | "fugitive" | "process") {
            return Err(ZbdError::new(format!(
                "invalid scope1 category '{}' (expected stationary, mobile, fugitive, or process)",
                act.category
            )));
        }
        if act.activity_qty.is_negative() {
            return Err(ZbdError::new(format!(
                "negative activity_qty for source '{}'",
                act.source_id
            )));
        }
        if act.emission_factor.is_negative() {
            return Err(ZbdError::new(format!(
                "negative emission_factor for source '{}'",
                act.source_id
            )));
        }

        let (canonical_gas, gwp) = lookup_ar6_gwp100(&act.gas)?;
        let gas_mass_kg = act.activity_qty.checked_mul(act.emission_factor)?;
        let kg_co2e = gas_mass_kg.checked_mul(gwp)?;
        let t_co2e = kg_co2e.checked_div(Fixed::THOUSAND)?;

        total_kg = total_kg.checked_add(kg_co2e)?;
        let cat_entry = by_category.entry(cat.clone()).or_insert(Fixed::ZERO);
        *cat_entry = cat_entry.checked_add(kg_co2e)?;
        let gas_entry = by_gas.entry(canonical_gas.to_string()).or_insert(Fixed::ZERO);
        *gas_entry = gas_entry.checked_add(kg_co2e)?;

        sources.push(Scope1SourceResult {
            source_id: act.source_id.clone(),
            category: cat,
            gas: canonical_gas.to_string(),
            activity_qty: act.activity_qty,
            emission_factor: act.emission_factor,
            gas_mass_kg,
            gwp100: gwp,
            kg_co2e,
            t_co2e,
        });
    }

    let total_t = total_kg.checked_div(Fixed::THOUSAND)?;
    Ok(Scope1Result {
        sources,
        by_category,
        by_gas,
        total_kg_co2e: total_kg,
        total_t_co2e: total_t,
    })
}

pub fn scope2_dual(input: &Scope2Input) -> ZbdResult<Scope2DualResult> {
    if input.kwh.is_negative()
        || input.grid_ef_kg_per_kwh.is_negative()
        || input.green_certificates_kwh.is_negative()
        || input.ppa_kwh.is_negative()
        || input.ppa_ef_kg_per_kwh.is_negative()
    {
        return Err(ZbdError::new("scope2 inputs cannot be negative"));
    }
    let residual_ef = input
        .residual_mix_ef_kg_per_kwh
        .unwrap_or(input.grid_ef_kg_per_kwh);
    if residual_ef.is_negative() {
        return Err(ZbdError::new("residual_mix_ef_kg_per_kwh cannot be negative"));
    }

    let location_kg = input.kwh.checked_mul(input.grid_ef_kg_per_kwh)?;
    let location_t = location_kg.checked_div(Fixed::THOUSAND)?;

    // Cap green power so PPA + certificates cannot exceed total consumption.
    let eff_ppa = input.ppa_kwh.min(input.kwh);
    let rem_after_ppa = input.kwh.checked_sub(eff_ppa)?;
    let eff_cert = input.green_certificates_kwh.min(rem_after_ppa);
    let effective_green = eff_ppa.checked_add(eff_cert)?;
    let total_claimed = input.ppa_kwh.checked_add(input.green_certificates_kwh)?;
    let capped_excess = total_claimed.checked_sub(effective_green)?.max(Fixed::ZERO);
    let uncovered = input.kwh.checked_sub(effective_green)?;

    let ppa_kg = eff_ppa.checked_mul(input.ppa_ef_kg_per_kwh)?;
    let uncov_kg = uncovered.checked_mul(residual_ef)?;
    let market_kg = ppa_kg.checked_add(uncov_kg)?;
    let market_t = market_kg.checked_div(Fixed::THOUSAND)?;

    let re_ratio_pct = if input.kwh.is_zero() {
        Fixed::ZERO
    } else {
        effective_green
            .checked_mul(Fixed::HUNDRED)?
            .checked_div(input.kwh)?
            .round_dp(4)
    };

    let market_reduction_kg = location_kg.checked_sub(market_kg)?;

    Ok(Scope2DualResult {
        kwh: input.kwh,
        location_based_kg_co2e: location_kg,
        location_based_t_co2e: location_t,
        market_based_kg_co2e: market_kg,
        market_based_t_co2e: market_t,
        effective_green_kwh: effective_green,
        capped_excess_kwh: capped_excess,
        uncovered_kwh: uncovered,
        re_ratio_pct,
        market_reduction_kg_co2e: market_reduction_kg,
    })
}

pub fn scope3_rollup(items: &[Scope3Item]) -> ZbdResult<Scope3Result> {
    let mut raw_items: Vec<(String, String, Fixed)> = Vec::with_capacity(items.len());
    let mut cat_totals: BTreeMap<String, Fixed> = BTreeMap::new();
    let mut total_kg = Fixed::ZERO;

    for it in items {
        if it.item_id.trim().is_empty() || it.category.trim().is_empty() {
            return Err(ZbdError::new("scope3 item_id and category cannot be empty"));
        }
        if it.activity_qty.is_negative() || it.emission_factor.is_negative() {
            return Err(ZbdError::new(format!(
                "negative activity_qty or emission_factor for scope3 item '{}'",
                it.item_id
            )));
        }
        let base_qty = if let Some(dist) = it.distance_km {
            if dist.is_negative() {
                return Err(ZbdError::new(format!(
                    "negative distance_km for scope3 item '{}'",
                    it.item_id
                )));
            }
            it.activity_qty.checked_mul(dist)?
        } else {
            it.activity_qty
        };
        let kg = base_qty.checked_mul(it.emission_factor)?;
        total_kg = total_kg.checked_add(kg)?;
        let ce = cat_totals.entry(it.category.clone()).or_insert(Fixed::ZERO);
        *ce = ce.checked_add(kg)?;
        raw_items.push((it.item_id.clone(), it.category.clone(), kg));
    }

    let mut item_results = Vec::with_capacity(raw_items.len());
    for (id, cat, kg) in raw_items {
        let t = kg.checked_div(Fixed::THOUSAND)?;
        let share_pct = if total_kg.is_zero() {
            Fixed::ZERO
        } else {
            kg.checked_mul(Fixed::HUNDRED)?.checked_div(total_kg)?.round_dp(4)
        };
        item_results.push(Scope3ItemResult {
            item_id: id,
            category: cat,
            kg_co2e: kg,
            t_co2e: t,
            share_pct,
        });
    }

    let mut by_category: Vec<Scope3CategorySummary> = cat_totals
        .into_iter()
        .map(|(cat, kg)| {
            let t = kg.checked_div(Fixed::THOUSAND)?;
            let share_pct = if total_kg.is_zero() {
                Fixed::ZERO
            } else {
                kg.checked_mul(Fixed::HUNDRED)?.checked_div(total_kg)?.round_dp(4)
            };
            Ok(Scope3CategorySummary {
                category: cat,
                kg_co2e: kg,
                t_co2e: t,
                share_pct,
            })
        })
        .collect::<ZbdResult<Vec<_>>>()?;

    by_category.sort_by(|a, b| {
        b.kg_co2e
            .cmp(&a.kg_co2e)
            .then_with(|| a.category.cmp(&b.category))
    });

    let top_category = by_category.first().map(|c| c.category.clone());
    let total_t = total_kg.checked_div(Fixed::THOUSAND)?;

    Ok(Scope3Result {
        items: item_results,
        by_category,
        total_kg_co2e: total_kg,
        total_t_co2e: total_t,
        top_category,
    })
}

pub fn org_inventory(input: &OrgInventoryInput) -> ZbdResult<OrgInventoryResult> {
    if input.organization.trim().is_empty() {
        return Err(ZbdError::new("organization name cannot be empty"));
    }
    let s1 = scope1_calc(&input.scope1_activities)?;
    let s2 = scope2_dual(&input.scope2_electricity)?;
    let s3 = scope3_rollup(&input.scope3_items)?;

    let s12_loc_kg = s1.total_kg_co2e.checked_add(s2.location_based_kg_co2e)?;
    let s12_mkt_kg = s1.total_kg_co2e.checked_add(s2.market_based_kg_co2e)?;
    let total_loc_kg = s12_loc_kg.checked_add(s3.total_kg_co2e)?;
    let total_mkt_kg = s12_mkt_kg.checked_add(s3.total_kg_co2e)?;

    let total_loc_t = total_loc_kg.checked_div(Fixed::THOUSAND)?;
    let total_mkt_t = total_mkt_kg.checked_div(Fixed::THOUSAND)?;
    let s12_loc_t = s12_loc_kg.checked_div(Fixed::THOUSAND)?;
    let s12_mkt_t = s12_mkt_kg.checked_div(Fixed::THOUSAND)?;

    let intensity_per_revenue = if let Some(rev) = input.revenue_million {
        if rev.is_negative() {
            return Err(ZbdError::new("revenue_million cannot be negative"));
        }
        if rev.is_zero() {
            None
        } else {
            Some(total_mkt_t.checked_div(rev)?.round_dp(4))
        }
    } else {
        None
    };

    let intensity_per_unit = if let Some(units) = input.production_units {
        if units.is_negative() {
            return Err(ZbdError::new("production_units cannot be negative"));
        }
        if units.is_zero() {
            None
        } else {
            Some(total_mkt_kg.checked_div(units)?.round_dp(4))
        }
    } else {
        None
    };

    let pct = |part: Fixed, whole: Fixed| -> ZbdResult<Fixed> {
        if whole.is_zero() {
            Ok(Fixed::ZERO)
        } else {
            Ok(part.checked_mul(Fixed::HUNDRED)?.checked_div(whole)?.round_dp(4))
        }
    };

    let residual = total_mkt_kg
        .checked_sub(s1.total_kg_co2e)?
        .checked_sub(s2.market_based_kg_co2e)?
        .checked_sub(s3.total_kg_co2e)?;

    let reconciliation = InventoryReconciliation {
        balanced: residual.is_zero(),
        scope1_share_pct: pct(s1.total_kg_co2e, total_mkt_kg)?,
        scope2_market_share_pct: pct(s2.market_based_kg_co2e, total_mkt_kg)?,
        scope3_share_pct: pct(s3.total_kg_co2e, total_mkt_kg)?,
        residual_kg_co2e: residual,
    };

    Ok(OrgInventoryResult {
        organization: input.organization.clone(),
        reporting_year: input.reporting_year,
        scope1: s1,
        scope2: s2,
        scope3: s3,
        scope12_location_t_co2e: s12_loc_t,
        scope12_market_t_co2e: s12_mkt_t,
        total_location_based_kg_co2e: total_loc_kg,
        total_location_based_t_co2e: total_loc_t,
        total_market_based_kg_co2e: total_mkt_kg,
        total_market_based_t_co2e: total_mkt_t,
        intensity_per_revenue_t_co2e: intensity_per_revenue,
        intensity_per_unit_kg_co2e: intensity_per_unit,
        reconciliation,
    })
}
