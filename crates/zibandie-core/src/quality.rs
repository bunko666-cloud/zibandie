use crate::error::{ZbdError, ZbdResult};
use crate::fixed::Fixed;
use crate::model::{
    DqrRecord, DqrResult, UncertaintyResult, UncertaintySource, UncertaintySourceResult,
};
use std::collections::BTreeMap;

/// PCAF / ISO Data Quality Rating (DQR 1.0-5.0, emissions-weighted).
pub fn dqr_score(records: &[DqrRecord]) -> ZbdResult<DqrResult> {
    if records.is_empty() {
        return Err(ZbdError::new("DQR records cannot be empty"));
    }

    let one = Fixed::from_int(1);
    let two = Fixed::from_int(2);
    let five = Fixed::from_int(5);

    let mut total_em = Fixed::ZERO;
    let mut weighted_sum = Fixed::ZERO;
    let mut primary_em = Fixed::ZERO;
    let mut tier_totals: BTreeMap<String, Fixed> = BTreeMap::new();
    for t in 1..=5 {
        tier_totals.insert(format!("tier_{}", t), Fixed::ZERO);
    }

    for r in records {
        if r.source_id.trim().is_empty() {
            return Err(ZbdError::new("DQR source_id cannot be empty"));
        }
        if r.emissions_tco2e.is_negative() {
            return Err(ZbdError::new(format!(
                "negative emissions for DQR record '{}'",
                r.source_id
            )));
        }
        if r.pcaf_score < one || r.pcaf_score > five {
            return Err(ZbdError::new(format!(
                "pcaf_score for '{}' must be in [1, 5]",
                r.source_id
            )));
        }

        total_em = total_em.checked_add(r.emissions_tco2e)?;
        weighted_sum = weighted_sum.checked_add(r.emissions_tco2e.checked_mul(r.pcaf_score)?)?;
        if r.pcaf_score <= two {
            primary_em = primary_em.checked_add(r.emissions_tco2e)?;
        }

        let bucket = (r.pcaf_score.to_f64().round() as i32).clamp(1, 5);
        let key = format!("tier_{}", bucket);
        if let Some(entry) = tier_totals.get_mut(&key) {
            *entry = entry.checked_add(r.emissions_tco2e)?;
        }
    }

    if total_em.is_zero() {
        return Err(ZbdError::new("total emissions for DQR must be strictly positive"));
    }

    let weighted_dqr = weighted_sum.checked_div(total_em)?.round_dp(4);
    let primary_share = primary_em
        .checked_mul(Fixed::HUNDRED)?
        .checked_div(total_em)?
        .round_dp(4);

    let mut tier_share_pct = BTreeMap::new();
    for (k, v) in tier_totals {
        let pct = v
            .checked_mul(Fixed::HUNDRED)?
            .checked_div(total_em)?
            .round_dp(4);
        tier_share_pct.insert(k, pct);
    }

    let dqr_f = weighted_dqr.to_f64();
    let audit_grade = if dqr_f <= 1.5 {
        "A_Assurance_Ready"
    } else if dqr_f <= 2.5 {
        "B_High"
    } else if dqr_f <= 3.5 {
        "C_Moderate"
    } else if dqr_f <= 4.5 {
        "D_Low"
    } else {
        "E_Estimate"
    }
    .to_string();

    Ok(DqrResult {
        total_emissions_tco2e: total_em,
        weighted_dqr_score: weighted_dqr,
        primary_data_share_pct: primary_share,
        tier_share_pct,
        audit_grade,
    })
}

/// IPCC Approach 1 quadrature error propagation for 95% confidence interval.
pub fn uncertainty_95(sources: &[UncertaintySource]) -> ZbdResult<UncertaintyResult> {
    if sources.is_empty() {
        return Err(ZbdError::new("uncertainty sources cannot be empty"));
    }

    let mut total_kg = Fixed::ZERO;
    let mut sum_var: f64 = 0.0;
    let mut per_source_tmp: Vec<(String, Fixed, f64, f64)> = Vec::with_capacity(sources.len());

    for s in sources {
        if s.source_id.trim().is_empty() {
            return Err(ZbdError::new("uncertainty source_id cannot be empty"));
        }
        if s.emissions_kg_co2e.is_negative()
            || s.ad_uncertainty_pct.is_negative()
            || s.ef_uncertainty_pct.is_negative()
        {
            return Err(ZbdError::new(format!(
                "negative emissions or uncertainty_pct for source '{}'",
                s.source_id
            )));
        }

        total_kg = total_kg.checked_add(s.emissions_kg_co2e)?;
        let ad = s.ad_uncertainty_pct.to_f64();
        let ef = s.ef_uncertainty_pct.to_f64();
        let combined_u = (ad * ad + ef * ef).sqrt();
        let e_f = s.emissions_kg_co2e.to_f64();
        let var_term = (e_f * combined_u).powi(2);
        sum_var += var_term;
        per_source_tmp.push((s.source_id.clone(), s.emissions_kg_co2e, combined_u, var_term));
    }

    if total_kg.is_zero() {
        return Err(ZbdError::new(
            "total emissions for uncertainty propagation must be strictly positive",
        ));
    }

    let total_rel_u = sum_var.sqrt() / total_kg.to_f64();
    let total_rel_u_fixed = Fixed::from_f64_checked(total_rel_u)?.round_dp(4);
    let half_width = total_kg
        .checked_mul(total_rel_u_fixed)?
        .checked_div(Fixed::HUNDRED)?
        .round_dp(4);
    let lower = total_kg.checked_sub(half_width)?.max(Fixed::ZERO);
    let upper = total_kg.checked_add(half_width)?;

    let mut out_sources = Vec::with_capacity(per_source_tmp.len());
    for (id, em, comb_u, var_term) in per_source_tmp {
        let var_share = if sum_var > 0.0 {
            (var_term / sum_var) * 100.0
        } else {
            0.0
        };
        out_sources.push(UncertaintySourceResult {
            source_id: id,
            emissions_kg_co2e: em,
            combined_uncertainty_pct: Fixed::from_f64_checked(comb_u)?.round_dp(4),
            variance_contribution_pct: Fixed::from_f64_checked(var_share)?.round_dp(4),
        });
    }

    Ok(UncertaintyResult {
        total_kg_co2e: total_kg,
        total_rel_uncertainty_pct: total_rel_u_fixed,
        half_width_kg_co2e: half_width,
        lower_kg_co2e: lower,
        upper_kg_co2e: upper,
        sources: out_sources,
    })
}
