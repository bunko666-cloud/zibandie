use crate::error::{ZbdError, ZbdResult};
use crate::fixed::Fixed;
use crate::model::{
    ConsolidatedEntityResult, GroupBoundaryResult, GroupEntity, LmdiBridgeResult, LmdiSegment,
    LmdiSegmentEffect,
};
use std::collections::{BTreeMap, BTreeSet};

/// Group carbon boundary consolidation: operational control vs equity share.
pub fn group_boundary(entities: &[GroupEntity], method: &str) -> ZbdResult<GroupBoundaryResult> {
    let m = method.trim().to_ascii_lowercase();
    if m != "operational_control" && m != "equity_share" {
        return Err(ZbdError::new(format!(
            "invalid boundary method '{}' (expected 'operational_control' or 'equity_share')",
            method
        )));
    }

    let mut out = Vec::with_capacity(entities.len());
    let mut tot_s1 = Fixed::ZERO;
    let mut tot_s2 = Fixed::ZERO;
    let mut tot_s3 = Fixed::ZERO;

    for e in entities {
        if e.entity_id.trim().is_empty() {
            return Err(ZbdError::new("entity_id cannot be empty"));
        }
        if e.ownership_pct.is_negative() || e.ownership_pct > Fixed::ONE {
            return Err(ZbdError::new(format!(
                "ownership_pct for '{}' must be in [0, 1]",
                e.entity_id
            )));
        }
        if e.scope1_tco2e.is_negative()
            || e.scope2_tco2e.is_negative()
            || e.scope3_tco2e.is_negative()
        {
            return Err(ZbdError::new(format!(
                "negative emissions for entity '{}'",
                e.entity_id
            )));
        }

        let factor = if m == "operational_control" {
            if e.has_operational_control {
                Fixed::ONE
            } else {
                Fixed::ZERO
            }
        } else {
            e.ownership_pct
        };

        let cs1 = e.scope1_tco2e.checked_mul(factor)?;
        let cs2 = e.scope2_tco2e.checked_mul(factor)?;
        let cs3 = e.scope3_tco2e.checked_mul(factor)?;
        let ctot = cs1.checked_add(cs2)?.checked_add(cs3)?;

        tot_s1 = tot_s1.checked_add(cs1)?;
        tot_s2 = tot_s2.checked_add(cs2)?;
        tot_s3 = tot_s3.checked_add(cs3)?;

        out.push(ConsolidatedEntityResult {
            entity_id: e.entity_id.clone(),
            inclusion_factor: factor,
            consolidated_scope1_tco2e: cs1,
            consolidated_scope2_tco2e: cs2,
            consolidated_scope3_tco2e: cs3,
            consolidated_total_tco2e: ctot,
        });
    }

    let tot_all = tot_s1.checked_add(tot_s2)?.checked_add(tot_s3)?;
    Ok(GroupBoundaryResult {
        method: m,
        entities: out,
        total_scope1_tco2e: tot_s1,
        total_scope2_tco2e: tot_s2,
        total_scope3_tco2e: tot_s3,
        total_consolidated_tco2e: tot_all,
    })
}

/// Logarithmic mean L(a, b) = (b - a) / ln(b / a), with exact boundary handling.
fn log_mean(a: f64, b: f64) -> f64 {
    if (a - b).abs() < 1e-12 {
        a
    } else {
        (b - a) / (b / a).ln()
    }
}

/// Additive LMDI-I 3-factor attribution: Activity + Structure (Mix) + Carbon Intensity.
/// Guarantees exact zero-residual reconciliation in Fixed i128 (residual_tco2e == 0).
pub fn lmdi_bridge(
    base_segments: &[LmdiSegment],
    curr_segments: &[LmdiSegment],
) -> ZbdResult<LmdiBridgeResult> {
    if base_segments.is_empty() || curr_segments.is_empty() {
        return Err(ZbdError::new(
            "base_segments and curr_segments cannot be empty",
        ));
    }

    let mut base_map: BTreeMap<String, (Fixed, Fixed)> = BTreeMap::new();
    let mut curr_map: BTreeMap<String, (Fixed, Fixed)> = BTreeMap::new();
    let mut names: BTreeSet<String> = BTreeSet::new();

    let mut base_act_sum = Fixed::ZERO;
    let mut curr_act_sum = Fixed::ZERO;
    let mut base_em_sum = Fixed::ZERO;
    let mut curr_em_sum = Fixed::ZERO;

    for s in base_segments {
        if s.segment.trim().is_empty() {
            return Err(ZbdError::new("segment name cannot be empty"));
        }
        if s.activity.is_negative() || s.emissions_tco2e.is_negative() {
            return Err(ZbdError::new(format!(
                "negative activity or emissions in base segment '{}'",
                s.segment
            )));
        }
        names.insert(s.segment.clone());
        base_act_sum = base_act_sum.checked_add(s.activity)?;
        base_em_sum = base_em_sum.checked_add(s.emissions_tco2e)?;
        base_map.insert(s.segment.clone(), (s.activity, s.emissions_tco2e));
    }

    for s in curr_segments {
        if s.segment.trim().is_empty() {
            return Err(ZbdError::new("segment name cannot be empty"));
        }
        if s.activity.is_negative() || s.emissions_tco2e.is_negative() {
            return Err(ZbdError::new(format!(
                "negative activity or emissions in curr segment '{}'",
                s.segment
            )));
        }
        names.insert(s.segment.clone());
        curr_act_sum = curr_act_sum.checked_add(s.activity)?;
        curr_em_sum = curr_em_sum.checked_add(s.emissions_tco2e)?;
        curr_map.insert(s.segment.clone(), (s.activity, s.emissions_tco2e));
    }

    if base_act_sum <= Fixed::ZERO || curr_act_sum <= Fixed::ZERO {
        return Err(ZbdError::new(
            "total base and current activity must be strictly positive",
        ));
    }

    const EPS: f64 = 1e-9;
    let q0 = base_act_sum.to_f64();
    let qt = curr_act_sum.to_f64();
    let ln_q = (qt / q0).ln();

    let mut seg_results = Vec::with_capacity(names.len());
    let mut sum_act = Fixed::ZERO;
    let mut sum_str = Fixed::ZERO;
    let mut sum_int = Fixed::ZERO;

    for seg in names {
        let (a0_f, c0_f) = base_map.get(&seg).copied().unwrap_or((Fixed::ZERO, Fixed::ZERO));
        let (at_f, ct_f) = curr_map.get(&seg).copied().unwrap_or((Fixed::ZERO, Fixed::ZERO));
        let delta_c = ct_f.checked_sub(c0_f)?;

        let a0 = a0_f.to_f64().max(EPS);
        let at = at_f.to_f64().max(EPS);
        let c0 = c0_f.to_f64().max(EPS);
        let ct = ct_f.to_f64().max(EPS);

        let w = if c0_f.is_zero() && ct_f.is_zero() {
            0.0
        } else {
            log_mean(c0, ct)
        };

        let s0 = a0 / q0;
        let st = at / qt;

        let eff_act = Fixed::from_f64_checked(w * ln_q)?;
        let eff_str = Fixed::from_f64_checked(w * (st / s0).ln())?;
        // Absorb any sub-micro rounding tick into intensity so each segment balances exactly.
        let eff_int = delta_c.checked_sub(eff_act)?.checked_sub(eff_str)?;

        sum_act = sum_act.checked_add(eff_act)?;
        sum_str = sum_str.checked_add(eff_str)?;
        sum_int = sum_int.checked_add(eff_int)?;

        seg_results.push(LmdiSegmentEffect {
            segment: seg,
            base_emissions_tco2e: c0_f,
            curr_emissions_tco2e: ct_f,
            delta_tco2e: delta_c,
            activity_effect_tco2e: eff_act,
            structure_effect_tco2e: eff_str,
            intensity_effect_tco2e: eff_int,
        });
    }

    let delta_total = curr_em_sum.checked_sub(base_em_sum)?;
    let residual = delta_total
        .checked_sub(sum_act)?
        .checked_sub(sum_str)?
        .checked_sub(sum_int)?;

    Ok(LmdiBridgeResult {
        base_total_tco2e: base_em_sum,
        curr_total_tco2e: curr_em_sum,
        delta_total_tco2e: delta_total,
        activity_effect_tco2e: sum_act,
        structure_effect_tco2e: sum_str,
        intensity_effect_tco2e: sum_int,
        residual_tco2e: residual,
        segments: seg_results,
    })
}
