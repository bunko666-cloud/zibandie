-- Taiwan Purple Crow Butterfly (zibandie v0.1.0) Live PG 19.0 Verification Suite
\set ON_ERROR_STOP on

-- 1. Verify all 15 zbd_* functions are IMMUTABLE + PARALLEL SAFE + STRICT
DO $$
DECLARE
  v_total int;
  v_pure int;
BEGIN
  SELECT count(*),
         count(*) FILTER (WHERE provolatile = 'i' AND proparallel = 's' AND proisstrict)
    INTO v_total, v_pure
    FROM pg_proc
   WHERE proname LIKE 'zbd_%';

  IF v_total <> 15 OR v_pure <> 15 THEN
    RAISE EXCEPTION 'Purity check failed: total=%, pure=% (expected 15/15)', v_total, v_pure;
  END IF;
  RAISE NOTICE 'PURITY_OK: %/% zbd_* functions are IMMUTABLE + PARALLEL SAFE + STRICT', v_pure, v_total;
END $$;

-- 2. Functional checks across all 5 modules
DO $$
DECLARE
  v_gwp numeric;
  v_res jsonb;
  v_pcf jsonb;
  v_hs  jsonb;
  v_code text;
BEGIN
  IF zbd_version() <> 'zibandie 0.1.0' THEN
    RAISE EXCEPTION 'zbd_version mismatch: %', zbd_version();
  END IF;

  v_gwp := zbd_gwp100('CH4_fossil', 10);
  IF v_gwp <> 298 THEN RAISE EXCEPTION 'gwp100 mismatch: %', v_gwp; END IF;

  v_res := zbd_scope1_calc('[{"source_id":"BOILER-1","category":"stationary","gas":"CO2","activity_qty":10000,"emission_factor":1.879}]'::jsonb);
  IF (v_res->>'total_kg_co2e')::numeric <> 18790 THEN RAISE EXCEPTION 'scope1 mismatch: %', v_res; END IF;

  v_res := zbd_scope2_dual('{"kwh":100000,"grid_ef_kg_per_kwh":0.494,"residual_mix_ef_kg_per_kwh":0.520,"green_certificates_kwh":30000,"ppa_kwh":20000,"ppa_ef_kg_per_kwh":0}'::jsonb);
  IF (v_res->>'re_ratio_pct')::numeric <> 50 THEN RAISE EXCEPTION 'scope2 mismatch: %', v_res; END IF;

  v_res := zbd_scope3_rollup('[{"item_id":"STEEL","category":"Cat1","activity_qty":100,"emission_factor":1850},{"item_id":"SHIP","category":"Cat4","activity_qty":100,"distance_km":5000,"emission_factor":0.015}]'::jsonb);
  IF (v_res->>'total_kg_co2e')::numeric <> 192500 THEN RAISE EXCEPTION 'scope3 mismatch: %', v_res; END IF;

  v_res := zbd_org_inventory('{
    "organization":"Formosa EV",
    "reporting_year":2026,
    "scope1_activities":[{"source_id":"B1","category":"stationary","gas":"CO2","activity_qty":1000,"emission_factor":2}],
    "scope2_electricity":{"kwh":10000,"grid_ef_kg_per_kwh":0.494,"green_certificates_kwh":4000},
    "scope3_items":[{"item_id":"M1","category":"Cat1","activity_qty":10,"emission_factor":100}],
    "revenue_million":10,
    "production_units":100
  }'::jsonb);
  IF NOT (v_res->'reconciliation'->>'balanced')::boolean THEN RAISE EXCEPTION 'org_inventory not balanced'; END IF;

  v_pcf := zbd_bom_pcf(
    '[{"parent":"EV-PACK","child":"MOD-CELL","qty":4,"scrap_rate":0},{"parent":"MOD-CELL","child":"CELL-LFP","qty":12,"scrap_rate":0.04}]'::jsonb,
    '[{"item":"CELL-LFP","material_ef":10},{"item":"EV-PACK","material_ef":20,"process_kwh":10,"grid_ef":0.5,"process_co2e":5}]'::jsonb
  );
  IF (v_pcf->'items'->'EV-PACK'->>'unit_pcf_kg_co2e')::numeric <> 530 THEN RAISE EXCEPTION 'bom_pcf mismatch: %', v_pcf; END IF;

  v_hs := zbd_pcf_hotspots(v_pcf, 2);
  IF v_hs->'hotspots'->0->>'item' <> 'CELL-LFP' THEN RAISE EXCEPTION 'pcf_hotspots mismatch: %', v_hs; END IF;

  v_res := zbd_pcf_allocate(100, '[{"product":"P1","mass_kg":1},{"product":"P2","mass_kg":1},{"product":"P3","mass_kg":1}]'::jsonb, 'mass');
  IF (v_res->>'residual')::numeric <> 0 THEN RAISE EXCEPTION 'pcf_allocate residual non-zero: %', v_res; END IF;

  v_res := zbd_tw_carbon_fee(100000, 'plan_b', 1, 25000);
  IF (v_res->>'fee_twd')::numeric <> 7500000 THEN RAISE EXCEPTION 'tw_carbon_fee mismatch: %', v_res; END IF;

  v_res := zbd_cbam_calc('{"product":"EV-PACK","export_tonnes":1000,"direct_embedded_tco2e_per_t":2.0,"indirect_embedded_tco2e_per_t":0.5,"eu_benchmark_tco2e_per_t":1.5,"cbam_phase_in_pct":0.025,"eu_ets_price_eur":75,"origin_carbon_price_twd":100,"fx_twd_per_eur":35,"include_indirect":true}'::jsonb);
  IF (v_res->>'cbam_certificates_required')::numeric <> 1037.5 THEN RAISE EXCEPTION 'cbam_calc mismatch: %', v_res; END IF;

  v_res := zbd_group_boundary('[{"entity_id":"HQ","ownership_pct":1.0,"has_operational_control":true,"scope1_tco2e":1000,"scope2_tco2e":500},{"entity_id":"JV","ownership_pct":0.4,"has_operational_control":false,"scope1_tco2e":500,"scope2_tco2e":500}]'::jsonb, 'equity_share');
  IF (v_res->>'total_consolidated_tco2e')::numeric <> 1900 THEN RAISE EXCEPTION 'group_boundary mismatch: %', v_res; END IF;

  v_res := zbd_lmdi_bridge(
    '[{"segment":"EV","activity":100,"emissions_tco2e":500},{"segment":"ICE","activity":100,"emissions_tco2e":900}]'::jsonb,
    '[{"segment":"EV","activity":160,"emissions_tco2e":640},{"segment":"ICE","activity":80,"emissions_tco2e":680}]'::jsonb
  );
  IF (v_res->>'residual_tco2e')::numeric <> 0 THEN RAISE EXCEPTION 'lmdi residual non-zero: %', v_res; END IF;

  v_res := zbd_dqr_score('[{"source_id":"S1","emissions_tco2e":800,"pcaf_score":1},{"source_id":"S2","emissions_tco2e":200,"pcaf_score":3}]'::jsonb);
  IF v_res->>'audit_grade' <> 'A_Assurance_Ready' THEN RAISE EXCEPTION 'dqr mismatch: %', v_res; END IF;

  v_res := zbd_uncertainty_95('[{"source_id":"B1","emissions_kg_co2e":1000,"ad_uncertainty_pct":3,"ef_uncertainty_pct":4}]'::jsonb);
  IF (v_res->>'total_rel_uncertainty_pct')::numeric <> 5 THEN RAISE EXCEPTION 'uncertainty mismatch: %', v_res; END IF;

  -- 3. SQLSTATE 22023 error handling tests
  BEGIN
    PERFORM zbd_bom_pcf('[{"parent":"A","child":"B","qty":1},{"parent":"B","child":"A","qty":1}]'::jsonb, '[]'::jsonb);
    RAISE EXCEPTION 'expected cycle error';
  EXCEPTION WHEN OTHERS THEN
    GET STACKED DIAGNOSTICS v_code = RETURNED_SQLSTATE;
    IF v_code <> '22023' THEN RAISE EXCEPTION 'expected SQLSTATE 22023 for cycle, got %', v_code; END IF;
  END;

  BEGIN
    PERFORM zbd_gwp100('CO2', -5);
    RAISE EXCEPTION 'expected negative mass error';
  EXCEPTION WHEN OTHERS THEN
    GET STACKED DIAGNOSTICS v_code = RETURNED_SQLSTATE;
    IF v_code <> '22023' THEN RAISE EXCEPTION 'expected SQLSTATE 22023 for negative mass, got %', v_code; END IF;
  END;

  BEGIN
    PERFORM zbd_pcf_allocate(100, '[{"product":"A","mass_kg":1}]'::jsonb, 'bad_method');
    RAISE EXCEPTION 'expected invalid allocation method error';
  EXCEPTION WHEN OTHERS THEN
    GET STACKED DIAGNOSTICS v_code = RETURNED_SQLSTATE;
    IF v_code <> '22023' THEN RAISE EXCEPTION 'expected SQLSTATE 22023 for bad method, got %', v_code; END IF;
  END;

  BEGIN
    PERFORM zbd_scope1_calc('{"bad":"json"}'::jsonb);
    RAISE EXCEPTION 'expected bad JSON error';
  EXCEPTION WHEN OTHERS THEN
    GET STACKED DIAGNOSTICS v_code = RETURNED_SQLSTATE;
    IF v_code <> '22023' THEN RAISE EXCEPTION 'expected SQLSTATE 22023 for bad JSON, got %', v_code; END IF;
  END;

  RAISE NOTICE 'ALL_FUNCTIONAL_AND_22023_CHECKS_PASSED';
END $$;
