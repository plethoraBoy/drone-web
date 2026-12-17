//! Development seed data (only when SEED_DEMO=true). Creates one admin user
//! and three SIMULATION drones explicitly labelled synthetic. Never seeded
//! in production unless an operator opts in.

use crate::{hash_password, AppState};

pub const DEMO_ORG: &str = "11111111-1111-1111-1111-111111111111";

pub async fn seed_demo(state: &AppState) {
    if !state.cfg.seed_demo {
        return;
    }
    let org: uuid::Uuid = DEMO_ORG.parse().unwrap();
    // Admin user
    let exists: i64 =
        sqlx::query_scalar("SELECT count(*) FROM users WHERE email='admin@skyline.local'")
            .fetch_one(&state.pool)
            .await
            .unwrap_or(0);
    if exists == 0 {
        if let Ok(hash) = hash_password("Admin123!") {
            let _ = sqlx::query(
                "INSERT INTO users (id,organization_id,email,password_hash,full_name,role) VALUES ($1,$2,'admin@skyline.local',$3,'Alex Carter','organization_admin')",
            )
            .bind(uuid::Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap())
            .bind(org)
            .bind(hash)
            .execute(&state.pool)
            .await;
            tracing::warn!(
                "seeded demo admin admin@skyline.local / Admin123! (SEED_DEMO=true only)"
            );
        }
    }
    // One operator user for assignments
    let ops: i64 =
        sqlx::query_scalar("SELECT count(*) FROM users WHERE email='operator@skyline.local'")
            .fetch_one(&state.pool)
            .await
            .unwrap_or(0);
    if ops == 0 {
        if let Ok(hash) = hash_password("Operator123!") {
            let _ = sqlx::query(
                "INSERT INTO users (organization_id,email,password_hash,full_name,role) VALUES ($1,'operator@skyline.local',$2,'Jamie Rivera','operator')",
            ).bind(org).bind(hash).execute(&state.pool).await;
        }
    }
    crate::audit(
        &state.pool,
        None,
        "seed.demo",
        "system",
        None,
        serde_json::json!({"note": "demo seed applied"}),
    )
    .await;
}

pub async fn seed_sim_drones(state: &AppState) {
    if !state.cfg.seed_demo {
        return;
    }
    let org: uuid::Uuid = DEMO_ORG.parse().unwrap();
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM drones WHERE integration_type='SIMULATION'")
            .fetch_one(&state.pool)
            .await
            .unwrap_or(0);
    if count > 0 {
        return;
    }
    let team: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM teams WHERE organization_id=$1 LIMIT 1")
            .bind(org)
            .fetch_optional(&state.pool)
            .await
            .ok()
            .flatten();
    let operator: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE email='operator@skyline.local'")
            .fetch_optional(&state.pool)
            .await
            .ok()
            .flatten();

    let drones = [
        (
            "DRN-SIM-001",
            "SIM-SN-001",
            "SkyHawk Survey 1",
            "DJI",
            "Matrice 350 RTK",
            51.5074,
            -0.1278,
            true,
        ),
        (
            "DRN-SIM-002",
            "SIM-SN-002",
            "SkyHawk Survey 2",
            "DJI",
            "Matrice 350 RTK",
            51.5210,
            -0.1050,
            true,
        ),
        (
            "DRN-SIM-003",
            "SIM-SN-003",
            "Inspecto X4 (Sim)",
            "Autel",
            "EVO Max 4T",
            51.4930,
            -0.1450,
            false,
        ),
    ];
    for (code, serial, name, mfr, model, lat, lng, flying) in drones {
        let caps = serde_json::json!({"telemetry":true,"position":true,"arm_disarm":true,"takeoff_land":true,"return_to_home":true,"mission_commands":true,"camera_control":true,"flight_logs":true});
        let hw = serde_json::json!({
            "flight_controller":"Pixhawk 6X (simulated)","firmware_version":"1.15.0-sim",
            "gps_module":"u-blox F9P (simulated)","imu":"ICM-42688 (simulated)","compass":"RM3100 (simulated)",
            "motors":"4x brushless (simulated)","esc":"4-in-1 60A (simulated)",
            "battery_type":"LiPo 6S","battery_capacity_mah":16000,
            "camera":"20MP zoom (simulated)","sensors":["downward_tof","thermal_sim"],
            "communication":"SiK telemetry radio (simulated)"});
        let _ = sqlx::query(
            "INSERT INTO drones (organization_id,team_id,assigned_operator_id,drone_code,serial_number,name,manufacturer,model,category,firmware_version,integration_type,status,health_status,hardware,capabilities,home_lat,home_lng,last_lat,last_lng) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'multi-rotor','1.15.0-sim','SIMULATION',$9,'HEALTHY',$10,$11,$12,$13,$12,$13) \
             ON CONFLICT DO NOTHING",
        )
        .bind(org).bind(team).bind(operator).bind(code).bind(serial).bind(name).bind(mfr).bind(model)
        .bind(if flying { "IN_FLIGHT" } else { "ONLINE" })
        .bind(hw).bind(caps).bind(lat).bind(lng)
        .execute(&state.pool).await;
        tracing::info!(drone = code, "seeded simulation drone");
    }
    // Simulation integration row
    let _ = sqlx::query(
        "INSERT INTO drone_integrations (organization_id,name,protocol,status,supported_devices,last_heartbeat_at,last_sync_at) \
         VALUES ($1,'Simulation Adapter','simulation','CONNECTED','SIM-* drones',now(),now())",
    ).bind(org).execute(&state.pool).await;
}
