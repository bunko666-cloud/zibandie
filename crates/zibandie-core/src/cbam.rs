use crate::error::{ZbdError, ZbdResult};
use crate::fixed::Fixed;
use crate::model::{CbamInput, CbamResult, TwCarbonFeeResult};

/// EU CBAM embedded emissions, EU ETS free-allocation phase-in deduction, and origin carbon price credit.
pub fn cbam_calc(input: &CbamInput) -> ZbdResult<CbamResult> {
    if input.product.trim().is_empty() {
        return Err(ZbdError::new("CBAM product cannot be empty"));
    }
    if input.export_tonnes.is_negative()
        || input.direct_embedded_tco2e_per_t.is_negative()
        || input.indirect_embedded_tco2e_per_t.is_negative()
        || input.eu_benchmark_tco2e_per_t.is_negative()
        || input.eu_ets_price_eur.is_negative()
        || input.origin_carbon_price_twd.is_negative()
    {
        return Err(ZbdError::new("CBAM quantities, emissions, and prices cannot be negative"));
    }
    if input.cbam_phase_in_pct.is_negative() || input.cbam_phase_in_pct > Fixed::ONE {
        return Err(ZbdError::new("cbam_phase_in_pct must be in [0, 1]"));
    }
    if input.fx_twd_per_eur <= Fixed::ZERO {
        return Err(ZbdError::new("fx_twd_per_eur must be strictly positive"));
    }

    let specific_embedded = if input.include_indirect {
        input
            .direct_embedded_tco2e_per_t
            .checked_add(input.indirect_embedded_tco2e_per_t)?
    } else {
        input.direct_embedded_tco2e_per_t
    };

    let free_alloc_ratio = Fixed::ONE.checked_sub(input.cbam_phase_in_pct)?;
    let free_alloc_per_t = input
        .eu_benchmark_tco2e_per_t
        .checked_mul(free_alloc_ratio)?;
    let chargeable_per_t = specific_embedded
        .checked_sub(free_alloc_per_t)?
        .max(Fixed::ZERO);

    let certs = input.export_tonnes.checked_mul(chargeable_per_t)?;
    let gross_eur = certs.checked_mul(input.eu_ets_price_eur)?;

    let origin_eur_per_t = input
        .origin_carbon_price_twd
        .checked_div(input.fx_twd_per_eur)?;
    let raw_credit_eur = certs.checked_mul(origin_eur_per_t)?;
    let origin_credit_eur = raw_credit_eur.min(gross_eur);

    let net_eur = gross_eur.checked_sub(origin_credit_eur)?;
    let net_twd = net_eur.checked_mul(input.fx_twd_per_eur)?;
    let eff_cost_per_t_twd = if input.export_tonnes.is_zero() {
        Fixed::ZERO
    } else {
        net_twd.checked_div(input.export_tonnes)?.round_dp(4)
    };

    Ok(CbamResult {
        product: input.product.clone(),
        export_tonnes: input.export_tonnes,
        specific_embedded_tco2e_per_t: specific_embedded,
        free_allocation_per_t: free_alloc_per_t,
        chargeable_tco2e_per_t: chargeable_per_t,
        cbam_certificates_required: certs,
        gross_eu_liability_eur: gross_eur.round_dp(4),
        origin_credit_eur: origin_credit_eur.round_dp(4),
        net_cbam_payable_eur: net_eur.round_dp(4),
        net_cbam_payable_twd: net_twd.round_dp(2),
        effective_carbon_cost_per_tonne_twd: eff_cost_per_t_twd,
    })
}

/// Taiwan Climate Change Response Act Carbon Fee calculation.
/// Plan tiers: general (300 TWD/tCO2e), plan_b (100 TWD/tCO2e), plan_a (50 TWD/tCO2e).
pub fn tw_carbon_fee(
    emissions_tco2e: Fixed,
    plan_tier: &str,
    k_factor: Fixed,
    threshold_tco2e: Fixed,
) -> ZbdResult<TwCarbonFeeResult> {
    if emissions_tco2e.is_negative() || threshold_tco2e.is_negative() {
        return Err(ZbdError::new(
            "emissions_tco2e and threshold_tco2e cannot be negative",
        ));
    }
    if k_factor <= Fixed::ZERO || k_factor > Fixed::ONE {
        return Err(ZbdError::new("k_factor must be in (0, 1]"));
    }

    let tier = plan_tier.trim().to_ascii_lowercase();
    let rate = match tier.as_str() {
        "general" => Fixed::from_int(300),
        "plan_b" => Fixed::from_int(100),
        "plan_a" => Fixed::from_int(50),
        _ => {
            return Err(ZbdError::new(format!(
                "invalid Taiwan carbon fee plan_tier '{}' (expected 'general', 'plan_b', or 'plan_a')",
                plan_tier
            )));
        }
    };

    let net_above = emissions_tco2e
        .checked_sub(threshold_tco2e)?
        .max(Fixed::ZERO);
    let chargeable = net_above.checked_mul(k_factor)?;
    let fee_twd = chargeable.checked_mul(rate)?.round_dp(2);
    let eff_rate = if emissions_tco2e.is_zero() {
        Fixed::ZERO
    } else {
        fee_twd.checked_div(emissions_tco2e)?.round_dp(4)
    };

    Ok(TwCarbonFeeResult {
        emissions_tco2e,
        plan_tier: tier,
        rate_twd_per_tco2e: rate,
        threshold_tco2e,
        k_factor,
        chargeable_tco2e: chargeable,
        fee_twd,
        effective_rate_twd_per_tco2e: eff_rate,
    })
}
