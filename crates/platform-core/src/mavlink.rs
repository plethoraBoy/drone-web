//! Minimal MAVLink v1/v2 codec and vehicle-state decoder for the GCS bridge.
//!
//! This is the wire layer only: it parses/encodes real MAVLink frames
//! (including CRC-16/MCRF4XX with per-message CRC_EXTRA seeds), decodes the
//! telemetry messages the platform persists, and encodes the COMMAND_LONG and
//! mission-protocol (MISSION_COUNT / MISSION_REQUEST[_INT] /
//! MISSION_ITEM[_INT] / MISSION_ACK) packets sent back to the vehicle.
//! It never fabricates telemetry: every value comes from a frame received
//! from the vehicle.

// ---------------------------------------------------------------- constants
pub const MAGIC_V1: u8 = 0xFE;
pub const MAGIC_V2: u8 = 0xFD;

pub const MSG_HEARTBEAT: u32 = 0;
pub const MSG_SYS_STATUS: u32 = 1;
pub const MSG_SET_MODE: u32 = 11;
pub const MSG_PARAM_REQUEST_LIST: u32 = 21;
pub const MSG_PARAM_VALUE: u32 = 22;
pub const MSG_PARAM_SET: u32 = 23;
pub const MSG_GPS_RAW_INT: u32 = 24;
pub const MSG_SCALED_IMU: u32 = 26;
pub const MSG_ATTITUDE: u32 = 30;
pub const MSG_GLOBAL_POSITION_INT: u32 = 33;
pub const MSG_SERVO_OUTPUT_RAW: u32 = 36;
pub const MSG_MISSION_ITEM: u32 = 39;
pub const MSG_MISSION_REQUEST: u32 = 40;
pub const MSG_MISSION_CURRENT: u32 = 42;
pub const MSG_MISSION_REQUEST_LIST: u32 = 43;
pub const MSG_MISSION_COUNT: u32 = 44;
pub const MSG_MISSION_ACK: u32 = 47;
pub const MSG_MISSION_REQUEST_INT: u32 = 51;
pub const MSG_MISSION_ITEM_INT: u32 = 73;
pub const MSG_VFR_HUD: u32 = 74;
pub const MSG_COMMAND_LONG: u32 = 76;
pub const MSG_COMMAND_ACK: u32 = 77;
pub const MSG_BATTERY_STATUS: u32 = 147;
pub const MSG_AUTOPILOT_VERSION: u32 = 148;
pub const MSG_CAMERA_INFORMATION: u32 = 259;
pub const MSG_MOUNT_ORIENTATION: u32 = 265;
pub const MSG_VIDEO_STREAM_INFORMATION: u32 = 269;
pub const MSG_GIMBAL_MANAGER_INFORMATION: u32 = 280;
pub const MSG_GIMBAL_DEVICE_INFORMATION: u32 = 283;
pub const MSG_GIMBAL_DEVICE_ATTITUDE_STATUS: u32 = 285;
pub const MSG_EKF_STATUS_REPORT: u32 = 193;
pub const MSG_ACTUATOR_OUTPUT_STATUS: u32 = 375;

// MAV_CMD ids used by the command bridge (MAVLink common dialect).
pub const MAV_CMD_NAV_LOITER_UNLIM: u16 = 17;
pub const MAV_CMD_NAV_RETURN_TO_LAUNCH: u16 = 20;
pub const MAV_CMD_NAV_LAND: u16 = 21;
pub const MAV_CMD_NAV_TAKEOFF: u16 = 22;
pub const MAV_CMD_DO_REPOSITION: u16 = 192;
pub const MAV_CMD_DO_PAUSE_CONTINUE: u16 = 193;
pub const MAV_CMD_COMPONENT_ARM_DISARM: u16 = 400;
pub const MAV_CMD_MISSION_START: u16 = 300;
pub const MAV_CMD_IMAGE_START_CAPTURE: u16 = 2000;
pub const MAV_CMD_NAV_WAYPOINT: u16 = 16;
// FMU mode + payload-bus commands (Pixhawk Payload Bus Standard software interface).
pub const MAV_CMD_DO_SET_MODE: u16 = 176;
pub const MAV_CMD_DO_SET_SERVO: u16 = 183;
pub const MAV_CMD_DO_REPEAT_SERVO: u16 = 184;
pub const MAV_CMD_DO_MOUNT_CONFIGURE: u16 = 204;
pub const MAV_CMD_DO_MOUNT_CONTROL: u16 = 205;
pub const MAV_CMD_DO_GRIPPER: u16 = 211;
pub const MAV_CMD_DO_MOUNT_CONTROL_QUAT: u16 = 220;
pub const MAV_CMD_REQUEST_MESSAGE: u16 = 512;
pub const MAV_CMD_REQUEST_CAMERA_INFORMATION: u16 = 521;
pub const MAV_CMD_IMAGE_STOP_CAPTURE: u16 = 2001;
pub const MAV_CMD_DO_TRIGGER_CONTROL: u16 = 2003;
pub const MAV_CMD_VIDEO_START_CAPTURE: u16 = 2500;
pub const MAV_CMD_VIDEO_STOP_CAPTURE: u16 = 2501;

/// MAV_COMPONENT ids for payload devices on the Pixhawk payload bus.
pub const COMP_AUTOPILOT1: u8 = 1;
pub const COMP_CAMERA1: u8 = 100;
pub const COMP_SERVO1: u8 = 140;
pub const COMP_GIMBAL1: u8 = 154;

/// MAV_BATTERY_CHARGE_STATE labels (smart battery / BMU reporting).
pub fn battery_charge_state_label(state: u8) -> &'static str {
    match state {
        0 => "UNDEFINED",
        1 => "OK",
        2 => "LOW",
        3 => "CRITICAL",
        4 => "EMERGENCY",
        5 => "FAILED",
        6 => "UNHEALTHY",
        7 => "CHARGING",
        8 => "DISCHARGING",
        _ => "UNKNOWN",
    }
}

/// MAV_FRAME values used by mission items.
pub const MAV_FRAME_GLOBAL_RELATIVE_ALT: u8 = 3;
pub const MAV_FRAME_GLOBAL_RELATIVE_ALT_INT: u8 = 6;

/// MAV_MISSION_RESULT values carried by MISSION_ACK.
pub const MAV_MISSION_ACCEPTED: u8 = 0;
pub const MAV_MISSION_ERROR: u8 = 1;
pub const MAV_MISSION_UNSUPPORTED_FRAME: u8 = 2;
pub const MAV_MISSION_UNSUPPORTED: u8 = 3;
pub const MAV_MISSION_NO_SPACE: u8 = 4;
pub const MAV_MISSION_INVALID: u8 = 5;
pub const MAV_MISSION_INVALID_SEQUENCE: u8 = 13;
pub const MAV_MISSION_DENIED: u8 = 14;
pub const MAV_MISSION_OPERATION_CANCELLED: u8 = 15;

pub fn mission_result_label(result: u8) -> &'static str {
    match result {
        MAV_MISSION_ACCEPTED => "ACCEPTED",
        MAV_MISSION_ERROR => "ERROR",
        MAV_MISSION_UNSUPPORTED_FRAME => "UNSUPPORTED_FRAME",
        MAV_MISSION_UNSUPPORTED => "UNSUPPORTED",
        MAV_MISSION_NO_SPACE => "NO_SPACE",
        MAV_MISSION_INVALID => "INVALID",
        6 => "INVALID_PARAM1",
        7 => "INVALID_PARAM2",
        8 => "INVALID_PARAM3",
        9 => "INVALID_PARAM4",
        10 => "INVALID_PARAM5_X",
        11 => "INVALID_PARAM6_Y",
        12 => "INVALID_PARAM7",
        MAV_MISSION_INVALID_SEQUENCE => "INVALID_SEQUENCE",
        MAV_MISSION_DENIED => "DENIED",
        MAV_MISSION_OPERATION_CANCELLED => "OPERATION_CANCELLED",
        _ => "UNKNOWN",
    }
}

/// MAV_AUTOPILOT ids.
pub const AUTOPILOT_ARDUPILOT: u8 = 3;
pub const AUTOPILOT_PX4: u8 = 12;

/// CRC_EXTRA seed per message id (from the MAVLink common dialect XML).
/// Frames for ids not listed here cannot have their CRC verified.
pub fn crc_extra(msgid: u32) -> Option<u8> {
    Some(match msgid {
        0 => 50,    // HEARTBEAT
        1 => 124,   // SYS_STATUS
        11 => 89,   // SET_MODE
        21 => 159,  // PARAM_REQUEST_LIST
        22 => 220,  // PARAM_VALUE
        23 => 168,  // PARAM_SET
        24 => 24,   // GPS_RAW_INT
        26 => 170,  // SCALED_IMU
        30 => 39,   // ATTITUDE
        33 => 104,  // GLOBAL_POSITION_INT
        36 => 222,  // SERVO_OUTPUT_RAW
        39 => 254,  // MISSION_ITEM
        40 => 230,  // MISSION_REQUEST
        42 => 28,   // MISSION_CURRENT
        43 => 132,  // MISSION_REQUEST_LIST
        44 => 221,  // MISSION_COUNT
        47 => 153,  // MISSION_ACK
        51 => 196,  // MISSION_REQUEST_INT
        73 => 38,   // MISSION_ITEM_INT
        74 => 20,   // VFR_HUD
        76 => 152,  // COMMAND_LONG
        77 => 143,  // COMMAND_ACK
        147 => 154, // BATTERY_STATUS
        148 => 178, // AUTOPILOT_VERSION
        259 => 92,  // CAMERA_INFORMATION
        265 => 26,  // MOUNT_ORIENTATION
        269 => 109, // VIDEO_STREAM_INFORMATION
        280 => 70,  // GIMBAL_MANAGER_INFORMATION
        283 => 74,  // GIMBAL_DEVICE_INFORMATION
        193 => 71,  // EKF_STATUS_REPORT
        285 => 137, // GIMBAL_DEVICE_ATTITUDE_STATUS
        375 => 251, // ACTUATOR_OUTPUT_STATUS
        _ => return None,
    })
}

// ---------------------------------------------------------------- CRC (X25)
fn crc_accumulate(byte: u8, crc: u16) -> u16 {
    let mut tmp: u8 = byte ^ (crc & 0xFF) as u8;
    tmp ^= tmp << 4;
    ((crc >> 8) ^ (tmp as u16) << 8 ^ (tmp as u16) << 3 ^ (tmp as u16) >> 4) & 0xFFFF
}

pub fn crc_calculate(data: &[u8]) -> u16 {
    data.iter()
        .fold(0xFFFFu16, |crc, b| crc_accumulate(*b, crc))
}

fn crc_with_extra(header_and_payload: &[u8], extra: u8) -> u16 {
    crc_accumulate(extra, crc_calculate(header_and_payload))
}

// ---------------------------------------------------------------- frames
#[derive(Debug, Clone)]
pub struct Frame {
    pub version: u8, // 1 or 2
    pub seq: u8,
    pub sysid: u8,
    pub compid: u8,
    pub msgid: u32,
    pub payload: Vec<u8>,
    /// `Some(true/false)` when the message id has a known CRC_EXTRA seed and
    /// the checksum was verified; `None` for unknown message ids.
    pub crc_checked: Option<bool>,
}

impl Frame {
    pub fn new_v2(sysid: u8, compid: u8, seq: u8, msgid: u32, payload: Vec<u8>) -> Self {
        Self {
            version: 2,
            seq,
            sysid,
            compid,
            msgid,
            payload,
            crc_checked: None,
        }
    }

    pub fn new_v1(sysid: u8, compid: u8, seq: u8, msgid: u32, payload: Vec<u8>) -> Self {
        Self {
            version: 1,
            seq,
            sysid,
            compid,
            msgid,
            payload,
            crc_checked: None,
        }
    }

    /// Serialize the frame (v2 unless constructed as v1). The payload is not
    /// zero-truncated, which is valid MAVLink (receivers pad to length).
    pub fn encode(&self) -> Vec<u8> {
        let extra = crc_extra(self.msgid).unwrap_or(0);
        let mut out = Vec::with_capacity(self.payload.len() + 22);
        if self.version == 1 {
            out.extend_from_slice(&[
                MAGIC_V1,
                self.payload.len() as u8,
                self.seq,
                self.sysid,
                self.compid,
                self.msgid as u8,
            ]);
        } else {
            out.extend_from_slice(&[
                MAGIC_V2,
                self.payload.len() as u8,
                0, // incompat flags (unsigned)
                0, // compat flags
                self.seq,
                self.sysid,
                self.compid,
                (self.msgid & 0xFF) as u8,
                ((self.msgid >> 8) & 0xFF) as u8,
                ((self.msgid >> 16) & 0xFF) as u8,
            ]);
        }
        out.extend_from_slice(&self.payload);
        let crc = crc_with_extra(&out[1..], extra);
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }
}

/// Incremental stream parser: handles partial frames, multiple frames per
/// chunk, garbage between frames and MAVLink v1/v2 mixed streams.
#[derive(Debug, Default)]
pub struct Parser {
    buf: Vec<u8>,
}

enum TryFrame {
    Complete { frame: Frame, total: usize },
    Incomplete,
}

fn is_magic(b: u8) -> bool {
    b == MAGIC_V1 || b == MAGIC_V2
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    fn try_frame(buf: &[u8], start: usize) -> TryFrame {
        let b = &buf[start..];
        if b.is_empty() || !is_magic(b[0]) {
            return TryFrame::Incomplete;
        }
        let v2 = b[0] == MAGIC_V2;
        let header = if v2 { 10 } else { 6 };
        if b.len() < header {
            return TryFrame::Incomplete;
        }
        let len = b[1] as usize;
        let signed = v2 && (b[2] & 0x01) != 0;
        let total = header + len + 2 + if signed { 13 } else { 0 };
        if b.len() < total {
            return TryFrame::Incomplete;
        }
        let msgid = if v2 {
            b[7] as u32 | (b[8] as u32) << 8 | (b[9] as u32) << 16
        } else {
            b[5] as u32
        };
        let given_crc = u16::from_le_bytes([b[header + len], b[header + len + 1]]);
        let crc_checked =
            crc_extra(msgid).map(|extra| crc_with_extra(&b[1..header + len], extra) == given_crc);
        TryFrame::Complete {
            frame: Frame {
                version: if v2 { 2 } else { 1 },
                seq: if v2 { b[4] } else { b[2] },
                sysid: if v2 { b[5] } else { b[3] },
                compid: if v2 { b[6] } else { b[4] },
                msgid,
                payload: b[header..header + len].to_vec(),
                crc_checked,
            },
            total,
        }
    }

    pub fn push(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        // Cap the buffer so a hostile stream cannot grow memory unbounded.
        if self.buf.len() > 64 * 1024 {
            let excess = self.buf.len() - 64 * 1024;
            self.buf.drain(..excess);
        }
        let mut frames = Vec::new();
        loop {
            // Resync on the first magic byte.
            let Some(start) = self.buf.iter().position(|b| is_magic(*b)) else {
                self.buf.clear();
                break;
            };
            if start > 0 {
                self.buf.drain(..start);
            }
            match Self::try_frame(&self.buf, 0) {
                TryFrame::Complete { frame, total } => {
                    if frame.crc_checked == Some(false) {
                        // Corrupt or false magic: skip one byte and resync.
                        self.buf.drain(..1);
                        continue;
                    }
                    frames.push(frame);
                    self.buf.drain(..total);
                    if self.buf.is_empty() {
                        break;
                    }
                }
                TryFrame::Incomplete => {
                    // Liveness guard: a false magic byte can claim a long
                    // frame and stall the parser. If a later magic byte
                    // already yields a complete CRC-valid frame, prefer it.
                    let mut rescued = false;
                    if self.buf.len() > 1 {
                        if let Some(rel) = self.buf[1..].iter().position(|b| is_magic(*b)) {
                            if let TryFrame::Complete { frame, .. } =
                                Self::try_frame(&self.buf, rel + 1)
                            {
                                if frame.crc_checked == Some(true) {
                                    self.buf.drain(..rel + 1);
                                    rescued = true;
                                }
                            }
                        }
                    }
                    if !rescued {
                        break;
                    }
                }
            }
        }
        frames
    }
}

// ---------------------------------------------------------------- readers
fn u8_at(p: &[u8], off: usize) -> Option<u8> {
    p.get(off).copied()
}
fn u16_at(p: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(p.get(off..off + 2)?.try_into().ok()?))
}
fn i16_at(p: &[u8], off: usize) -> Option<i16> {
    Some(i16::from_le_bytes(p.get(off..off + 2)?.try_into().ok()?))
}
fn u32_at(p: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(p.get(off..off + 4)?.try_into().ok()?))
}
fn i32_at(p: &[u8], off: usize) -> Option<i32> {
    Some(i32::from_le_bytes(p.get(off..off + 4)?.try_into().ok()?))
}
fn u64_at(p: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_le_bytes(p.get(off..off + 8)?.try_into().ok()?))
}
fn f32_at(p: &[u8], off: usize) -> Option<f32> {
    Some(f32::from_le_bytes(p.get(off..off + 4)?.try_into().ok()?))
}
fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}
/// NUL-padded fixed-length string (char[N] fields); tolerates truncation.
fn str_at(p: &[u8], off: usize, len: usize) -> String {
    let end = (off + len).min(p.len());
    if off >= end {
        return String::new();
    }
    String::from_utf8_lossy(&p[off..end])
        .trim_end_matches(['\0', ' '])
        .to_string()
}

// ---------------------------------------------------------------- messages
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Heartbeat {
    pub custom_mode: u32,
    pub mav_type: u8,
    pub autopilot: u8,
    pub base_mode: u8,
    pub system_status: u8,
    pub mavlink_version: u8,
}
impl Heartbeat {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            custom_mode: u32_at(p, 0)?,
            mav_type: u8_at(p, 4)?,
            autopilot: u8_at(p, 5)?,
            base_mode: u8_at(p, 6)?,
            system_status: u8_at(p, 7)?,
            mavlink_version: u8_at(p, 8)?,
        })
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut out = self.custom_mode.to_le_bytes().to_vec();
        out.extend_from_slice(&[
            self.mav_type,
            self.autopilot,
            self.base_mode,
            self.system_status,
            self.mavlink_version,
        ]);
        out
    }
    pub fn armed(&self) -> bool {
        self.base_mode & 0x80 != 0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GpsRawInt {
    pub time_usec: u64,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_m: f64,
    pub eph_m: f64,
    pub vel_ms: f64,
    pub cog_deg: f64,
    pub fix_type: u8,
    pub satellites: u8,
}
impl GpsRawInt {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            time_usec: u64_at(p, 0)?,
            lat_deg: i32_at(p, 8)? as f64 / 1e7,
            lon_deg: i32_at(p, 12)? as f64 / 1e7,
            alt_m: i32_at(p, 16)? as f64 / 1000.0,
            eph_m: u16_at(p, 20)? as f64 / 100.0,
            vel_ms: u16_at(p, 24)? as f64 / 100.0,
            cog_deg: u16_at(p, 26)? as f64 / 100.0,
            fix_type: u8_at(p, 28)?,
            satellites: u8_at(p, 29)?,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Attitude {
    pub time_boot_ms: u32,
    pub roll_deg: f64,
    pub pitch_deg: f64,
    pub yaw_deg: f64,
}
impl Attitude {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            time_boot_ms: u32_at(p, 0)?,
            roll_deg: f32_at(p, 4)?.to_degrees() as f64,
            pitch_deg: f32_at(p, 8)?.to_degrees() as f64,
            yaw_deg: (f32_at(p, 12)?.to_degrees() as f64).rem_euclid(360.0),
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GlobalPositionInt {
    pub time_boot_ms: u32,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_m: f64,
    pub relative_alt_m: f64,
    pub vx_ms: f64,
    pub vy_ms: f64,
    pub vz_ms: f64,
    pub heading_deg: Option<f64>,
}
impl GlobalPositionInt {
    pub fn decode(p: &[u8]) -> Option<Self> {
        let hdg = u16_at(p, 26)?;
        Some(Self {
            time_boot_ms: u32_at(p, 0)?,
            lat_deg: i32_at(p, 4)? as f64 / 1e7,
            lon_deg: i32_at(p, 8)? as f64 / 1e7,
            alt_m: i32_at(p, 12)? as f64 / 1000.0,
            relative_alt_m: i32_at(p, 16)? as f64 / 1000.0,
            vx_ms: i16_at(p, 20)? as f64 / 100.0,
            vy_ms: i16_at(p, 22)? as f64 / 100.0,
            vz_ms: i16_at(p, 24)? as f64 / 100.0,
            heading_deg: if hdg == u16::MAX || hdg > 35999 {
                None
            } else {
                Some(hdg as f64 / 100.0)
            },
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VfrHud {
    pub airspeed: f64,
    pub groundspeed: f64,
    pub heading_deg: f64,
    pub throttle: u16,
    pub alt_m: f64,
    pub climb_ms: f64,
}
impl VfrHud {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            airspeed: f32_at(p, 0)? as f64,
            groundspeed: f32_at(p, 4)? as f64,
            heading_deg: (i16_at(p, 8)? as f64).rem_euclid(360.0),
            throttle: u16_at(p, 10)?,
            alt_m: f32_at(p, 12)? as f64,
            climb_ms: f32_at(p, 16)? as f64,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BatteryStatus {
    pub id: u8,
    pub battery_function: u8,
    pub battery_type: u8,
    pub temperature_c: f64,
    /// Pack voltage (V): sum of the reported cell voltages, or the single
    /// pack entry when the sender only fills voltages[0].
    pub voltage_v: f64,
    pub voltages_mv: [u16; 10],
    pub voltages_ext_mv: [u16; 4],
    pub current_a: f64,
    pub remaining_pct: Option<f64>,
    pub current_consumed_mah: i32,
    pub energy_consumed: i32,
    /// Extension fields (MAVLink 2): -1/0 when the sender does not provide them.
    pub time_remaining_s: i32,
    pub charge_state: u8,
    pub mode: u8,
    pub fault_bitmask: u32,
}
impl BatteryStatus {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire order (size-sorted base fields, then extensions):
        // current_consumed i32@0, energy_consumed i32@4, temperature i16@8,
        // voltages u16[10]@10, current_battery i16@30, id u8@32,
        // battery_function u8@33, type u8@34, battery_remaining i8@35,
        // time_remaining i32@36, charge_state u8@40, voltages_ext u16[4]@41,
        // mode u8@49, fault_bitmask u32@50.
        let mut voltages = [0u16; 10];
        for (i, v) in voltages.iter_mut().enumerate() {
            *v = u16_at(p, 10 + i * 2)?;
        }
        let mut voltages_ext = [0u16; 4];
        for (i, v) in voltages_ext.iter_mut().enumerate() {
            *v = u16_at(p, 41 + i * 2).unwrap_or(0);
        }
        let remaining = u8_at(p, 35)? as i8;
        let mut b = Self {
            id: u8_at(p, 32)?,
            battery_function: u8_at(p, 33)?,
            battery_type: u8_at(p, 34)?,
            temperature_c: i16_at(p, 8)? as f64 / 100.0,
            voltage_v: 0.0,
            voltages_mv: voltages,
            voltages_ext_mv: voltages_ext,
            current_a: i16_at(p, 30)? as f64 / 100.0,
            remaining_pct: if remaining < 0 {
                None
            } else {
                Some(remaining as f64)
            },
            current_consumed_mah: i32_at(p, 0)?,
            energy_consumed: i32_at(p, 4)?,
            time_remaining_s: i32_at(p, 36).unwrap_or(-1),
            charge_state: u8_at(p, 40).unwrap_or(0),
            mode: u8_at(p, 49).unwrap_or(0),
            fault_bitmask: u32_at(p, 50).unwrap_or(0),
        };
        b.voltage_v = b.cell_voltages_v().iter().sum();
        Some(b)
    }
    /// Reported cell voltages in volts (zero / UINT16_MAX entries excluded).
    pub fn cell_voltages_v(&self) -> Vec<f64> {
        self.voltages_mv
            .iter()
            .chain(self.voltages_ext_mv.iter())
            .filter(|v| **v != 0 && **v != u16::MAX)
            .map(|v| *v as f64 / 1000.0)
            .collect()
    }
    pub fn charge_state_label(&self) -> &'static str {
        battery_charge_state_label(self.charge_state)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SysStatus {
    pub voltage_v: f64,
    pub current_a: f64,
    pub remaining_pct: Option<f64>,
    pub load: u16,
    /// MAV_SYS_STATUS_SENSOR bitfields (present / enabled / healthy).
    pub sensors_present: u32,
    pub sensors_enabled: u32,
    pub sensors_health: u32,
    pub drop_rate_comm: u16,
    pub errors_comm: u16,
    /// Extension sensor bitfields (present when the sender includes them).
    pub sensors_present_ext: Option<u32>,
    pub sensors_enabled_ext: Option<u32>,
    pub sensors_health_ext: Option<u32>,
}
impl SysStatus {
    pub fn decode(p: &[u8]) -> Option<Self> {
        let remaining = u8_at(p, 30)? as i8;
        Some(Self {
            voltage_v: u16_at(p, 14)? as f64 / 1000.0,
            current_a: i16_at(p, 16)? as f64 / 100.0,
            remaining_pct: if remaining < 0 {
                None
            } else {
                Some(remaining as f64)
            },
            load: u16_at(p, 12)?,
            sensors_present: u32_at(p, 0)?,
            sensors_enabled: u32_at(p, 4)?,
            sensors_health: u32_at(p, 8)?,
            drop_rate_comm: u16_at(p, 18)?,
            errors_comm: u16_at(p, 20)?,
            sensors_present_ext: u32_at(p, 31),
            sensors_enabled_ext: u32_at(p, 35),
            sensors_health_ext: u32_at(p, 39),
        })
    }
    /// Enabled sensors reporting an error (enabled & ~healthy).
    pub fn degraded_sensors(&self) -> u32 {
        self.sensors_enabled & !self.sensors_health
    }
}

/// AUTOPILOT_VERSION (148): FMU identity — board version and hardware uid.
/// `board_version` is vendor-defined (PX4 board ids on PX4 FMUs).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AutopilotVersion {
    pub capabilities: u64,
    pub uid: u64,
    pub flight_sw_version: u32,
    pub middleware_sw_version: u32,
    pub os_sw_version: u32,
    pub board_version: u32,
    pub vendor_id: u16,
    pub product_id: u16,
}
impl AutopilotVersion {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: capabilities u64@0, uid u64@8, flight_sw u32@16,
        // middleware_sw u32@20, os_sw u32@24, board_version u32@28,
        // vendor_id u16@32, product_id u16@34 (remainder custom-version
        // strings + uid2 are not needed by the platform).
        Some(Self {
            capabilities: u64_at(p, 0)?,
            uid: u64_at(p, 8)?,
            flight_sw_version: u32_at(p, 16)?,
            middleware_sw_version: u32_at(p, 20)?,
            os_sw_version: u32_at(p, 24)?,
            board_version: u32_at(p, 28)?,
            vendor_id: u16_at(p, 32).unwrap_or(0),
            product_id: u16_at(p, 34).unwrap_or(0),
        })
    }
}

/// SERVO_OUTPUT_RAW (36): actuator PWM outputs (µs) per port.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ServoOutputRaw {
    pub time_usec: u32,
    pub port: u8,
    pub servo_us: [u16; 16],
}
impl ServoOutputRaw {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: time_usec u32@0, servo1..8 u16@4, port u8@20,
        // servo9..16 u16@21 (extensions, optional).
        let mut servo_us = [0u16; 16];
        for (i, s) in servo_us.iter_mut().take(8).enumerate() {
            *s = u16_at(p, 4 + i * 2)?;
        }
        for (i, s) in servo_us.iter_mut().skip(8).enumerate() {
            *s = u16_at(p, 21 + i * 2).unwrap_or(0);
        }
        Some(Self {
            time_usec: u32_at(p, 0)?,
            port: u8_at(p, 20)?,
            servo_us,
        })
    }
}

/// MOUNT_ORIENTATION (265): legacy gimbal mount angles (radians on the wire).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MountOrientation {
    pub time_boot_ms: u32,
    pub roll_deg: f64,
    pub pitch_deg: f64,
    pub yaw_deg: f64,
}
impl MountOrientation {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            time_boot_ms: u32_at(p, 0)?,
            roll_deg: f32_at(p, 4)?.to_degrees() as f64,
            pitch_deg: f32_at(p, 8)?.to_degrees() as f64,
            yaw_deg: (f32_at(p, 12)?.to_degrees() as f64).rem_euclid(360.0),
        })
    }
}

/// GIMBAL_DEVICE_INFORMATION (283): identity + limits of a Pixhawk-bus gimbal.
#[derive(Debug, Clone, PartialEq)]
pub struct GimbalDeviceInformation {
    pub vendor_name: String,
    pub model_name: String,
    pub custom_name: String,
    pub firmware_version: u32,
    pub hardware_version: u32,
    pub uid: u64,
    pub cap_flags: u16,
    pub roll_min_deg: f64,
    pub roll_max_deg: f64,
    pub pitch_min_deg: f64,
    pub pitch_max_deg: f64,
    pub yaw_min_deg: f64,
    pub yaw_max_deg: f64,
    pub gimbal_device_id: u8,
}
impl GimbalDeviceInformation {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: uid u64@0, time_boot_ms u32@8, firmware u32@12, hardware u32@16,
        // limits f32[6]@20, cap_flags u16@44, custom_cap_flags u16@46,
        // names char[32] x3 @48, gimbal_device_id u8@144 (extension).
        let lim = |off: usize| f32_at(p, off).map(|v| v.to_degrees() as f64);
        Some(Self {
            vendor_name: str_at(p, 48, 32),
            model_name: str_at(p, 80, 32),
            custom_name: str_at(p, 112, 32),
            firmware_version: u32_at(p, 12)?,
            hardware_version: u32_at(p, 16)?,
            uid: u64_at(p, 0)?,
            cap_flags: u16_at(p, 44)?,
            roll_min_deg: lim(20)?,
            roll_max_deg: lim(24)?,
            pitch_min_deg: lim(28)?,
            pitch_max_deg: lim(32)?,
            yaw_min_deg: lim(36)?,
            yaw_max_deg: lim(40)?,
            gimbal_device_id: u8_at(p, 144).unwrap_or(0),
        })
    }
}

/// GIMBAL_MANAGER_INFORMATION (280): high-level gimbal capability summary.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GimbalManagerInformation {
    pub time_boot_ms: u32,
    pub cap_flags: u32,
    pub gimbal_device_id: u8,
    pub roll_min_deg: f64,
    pub roll_max_deg: f64,
    pub pitch_min_deg: f64,
    pub pitch_max_deg: f64,
    pub yaw_min_deg: f64,
    pub yaw_max_deg: f64,
}
impl GimbalManagerInformation {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: time_boot_ms u32@0, cap_flags u32@4, limits f32[6]@8,
        // gimbal_device_id u8@32.
        let lim = |off: usize| f32_at(p, off).map(|v| v.to_degrees() as f64);
        Some(Self {
            time_boot_ms: u32_at(p, 0)?,
            cap_flags: u32_at(p, 4)?,
            gimbal_device_id: u8_at(p, 32)?,
            roll_min_deg: lim(8)?,
            roll_max_deg: lim(12)?,
            pitch_min_deg: lim(16)?,
            pitch_max_deg: lim(20)?,
            yaw_min_deg: lim(24)?,
            yaw_max_deg: lim(28)?,
        })
    }
}

/// GIMBAL_DEVICE_ATTITUDE_STATUS (285): live gimbal attitude (quaternion).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GimbalDeviceAttitudeStatus {
    pub target_system: u8,
    pub target_component: u8,
    pub time_boot_ms: u32,
    pub flags: u16,
    pub q: [f32; 4], // w, x, y, z
    pub angular_velocity: [f32; 3],
    pub failure_flags: u32,
    pub gimbal_device_id: u8,
}
impl GimbalDeviceAttitudeStatus {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: time_boot_ms u32@0, q f32[4]@4, angular_velocity f32[3]@20,
        // failure_flags u32@32, flags u16@36, target_system u8@38,
        // target_component u8@39, gimbal_device_id u8@48 (extension).
        let mut q = [0f32; 4];
        for (i, v) in q.iter_mut().enumerate() {
            *v = f32_at(p, 4 + i * 4)?;
        }
        let mut angular_velocity = [0f32; 3];
        for (i, v) in angular_velocity.iter_mut().enumerate() {
            *v = f32_at(p, 20 + i * 4)?;
        }
        Some(Self {
            target_system: u8_at(p, 38)?,
            target_component: u8_at(p, 39)?,
            time_boot_ms: u32_at(p, 0)?,
            flags: u16_at(p, 36)?,
            q,
            angular_velocity,
            failure_flags: u32_at(p, 32)?,
            gimbal_device_id: u8_at(p, 48).unwrap_or(0),
        })
    }
    /// (roll, pitch, yaw) in degrees from the attitude quaternion.
    pub fn euler_deg(&self) -> (f64, f64, f64) {
        let (w, x, y, z) = (
            self.q[0] as f64,
            self.q[1] as f64,
            self.q[2] as f64,
            self.q[3] as f64,
        );
        let roll = (2.0 * (w * x + y * z))
            .atan2(1.0 - 2.0 * (x * x + y * y))
            .to_degrees();
        let pitch = (2.0 * (w * y - z * x)).clamp(-1.0, 1.0).asin().to_degrees();
        let yaw = (2.0 * (w * z + x * y))
            .atan2(1.0 - 2.0 * (y * y + z * z))
            .to_degrees()
            .rem_euclid(360.0);
        (roll, pitch, yaw)
    }
}

/// CAMERA_INFORMATION (259): identity/capabilities of a bus camera.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraInformation {
    pub vendor_name: String,
    pub model_name: String,
    pub firmware_version: u32,
    pub focal_length_mm: f64,
    pub sensor_size_h_mm: f64,
    pub sensor_size_v_mm: f64,
    pub resolution_h: u16,
    pub resolution_v: u16,
    pub lens_id: u8,
    pub flags: u32,
    pub cam_definition_uri: String,
    pub gimbal_device_id: u8,
    pub camera_device_id: u8,
}
impl CameraInformation {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: time_boot_ms u32@0, firmware_version u32@4, focal_length f32@8,
        // sensor_size_h f32@12, sensor_size_v f32@16, flags u32@20,
        // resolution_h u16@24, resolution_v u16@26, cam_definition_version u16@28,
        // vendor_name char[32]@30, model_name char[32]@62, lens_id u8@94,
        // cam_definition_uri char[140]@95, gimbal_device_id u8@235 (ext),
        // camera_device_id u8@236 (ext).
        Some(Self {
            vendor_name: str_at(p, 30, 32),
            model_name: str_at(p, 62, 32),
            firmware_version: u32_at(p, 4)?,
            focal_length_mm: f32_at(p, 8)? as f64,
            sensor_size_h_mm: f32_at(p, 12)? as f64,
            sensor_size_v_mm: f32_at(p, 16)? as f64,
            resolution_h: u16_at(p, 24)?,
            resolution_v: u16_at(p, 26)?,
            lens_id: u8_at(p, 94)?,
            flags: u32_at(p, 20)?,
            cam_definition_uri: str_at(p, 95, 140),
            gimbal_device_id: u8_at(p, 235).unwrap_or(0),
            camera_device_id: u8_at(p, 236).unwrap_or(0),
        })
    }
}

/// VIDEO_STREAM_INFORMATION (269): streaming endpoint of a bus camera.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoStreamInformation {
    pub stream_id: u8,
    pub count: u8,
    pub stream_type: u8,
    pub flags: u16,
    pub framerate: f64,
    pub resolution_h: u16,
    pub resolution_v: u16,
    pub bitrate: u32,
    pub rotation_deg: u16,
    pub hfov_deg: u16,
    pub name: String,
    pub uri: String,
    pub encoding: u8,
    pub camera_device_id: u8,
}
impl VideoStreamInformation {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: framerate f32@0, bitrate u32@4, flags u16@8, resolution_h u16@10,
        // resolution_v u16@12, rotation u16@14, hfov u16@16, stream_id u8@18,
        // count u8@19, type u8@20, name char[32]@21, uri char[160]@53,
        // encoding u8@213 (ext), camera_device_id u8@214 (ext).
        Some(Self {
            stream_id: u8_at(p, 18)?,
            count: u8_at(p, 19)?,
            stream_type: u8_at(p, 20)?,
            flags: u16_at(p, 8)?,
            framerate: f32_at(p, 0)? as f64,
            resolution_h: u16_at(p, 10)?,
            resolution_v: u16_at(p, 12)?,
            bitrate: u32_at(p, 4)?,
            rotation_deg: u16_at(p, 14)?,
            hfov_deg: u16_at(p, 16)?,
            name: str_at(p, 21, 32),
            uri: str_at(p, 53, 160),
            encoding: u8_at(p, 213).unwrap_or(0),
            camera_device_id: u8_at(p, 214).unwrap_or(0),
        })
    }
}

/// ACTUATOR_OUTPUT_STATUS (375): normalized actuator outputs (MAIN/AUX ports).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ActuatorOutputStatus {
    pub time_usec: u64,
    pub active: u32, // bitmask: actuator i active if bit i set
    pub actuator: [f32; 32],
}
impl ActuatorOutputStatus {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: time_usec u64@0, active u32@8, actuator f32[32]@12.
        let mut actuator = [0f32; 32];
        for (i, v) in actuator.iter_mut().enumerate() {
            *v = f32_at(p, 12 + i * 4).unwrap_or(0.0);
        }
        Some(Self {
            time_usec: u64_at(p, 0)?,
            active: u32_at(p, 8)?,
            actuator,
        })
    }
}

/// SCALED_IMU (26): raw accelerometer/gyro/magnetometer (ArduPilot/PX4 IMUs).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScaledImu {
    pub time_boot_ms: u32,
    /// Accelerometer in m/s² (wire: milli-g).
    pub accel_ms2: [f64; 3],
    /// Gyroscope in rad/s (wire: milliradians/s).
    pub gyro_rad_s: [f64; 3],
    /// Magnetometer in gauss (wire: milligauss).
    pub mag_gauss: [f64; 3],
    pub temperature_c: f64,
}
impl ScaledImu {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: time_boot_ms u32@0, xacc/yacc/zacc i16@4, xgyro/ygyro/zgyro i16@10,
        // xmag/ymag/zmag i16@16, temperature i16@22 (centidegrees C).
        let mg = |off: usize| i16_at(p, off).map(|v| v as f64 * 9.80665 / 1000.0);
        let mr = |off: usize| i16_at(p, off).map(|v| v as f64 / 1000.0);
        let mgauss = |off: usize| i16_at(p, off).map(|v| v as f64 / 1000.0);
        Some(Self {
            time_boot_ms: u32_at(p, 0)?,
            accel_ms2: [mg(4)?, mg(6)?, mg(8)?],
            gyro_rad_s: [mr(10)?, mr(12)?, mr(14)?],
            mag_gauss: [mgauss(16)?, mgauss(18)?, mgauss(20)?],
            temperature_c: i16_at(p, 22)? as f64 / 100.0,
        })
    }
}

/// EKF_STATUS_REPORT (193): estimator variances + degraded flags.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct EkfStatusReport {
    pub velocity_variance: f32,
    pub pos_horiz_variance: f32,
    pub pos_vert_variance: f32,
    pub compass_variance: f32,
    pub terrain_alt_variance: f32,
    pub flags: u16,
    pub airspeed_variance: f32,
}
impl EkfStatusReport {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: velocity f32@0, pos_horiz f32@4, pos_vert f32@8,
        // compass f32@12, terrain_alt f32@16, flags u16@20,
        // airspeed_variance f32@22 (extension, optional).
        Some(Self {
            velocity_variance: f32_at(p, 0)?,
            pos_horiz_variance: f32_at(p, 4)?,
            pos_vert_variance: f32_at(p, 8)?,
            compass_variance: f32_at(p, 12)?,
            terrain_alt_variance: f32_at(p, 16)?,
            flags: u16_at(p, 20)?,
            airspeed_variance: f32_at(p, 22).unwrap_or(0.0),
        })
    }
    /// Any of the attitude/velocity/position error bits (0..=4) set.
    pub fn degraded(&self) -> bool {
        self.flags & 0x1F != 0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CommandAck {
    pub command: u16,
    pub result: u8,
    pub progress: u8,
    pub result_param2: i32,
}
impl CommandAck {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            command: u16_at(p, 0)?,
            result: u8_at(p, 2)?,
            progress: u8_at(p, 3)?,
            result_param2: i32_at(p, 4)?,
        })
    }
    pub fn result_label(&self) -> &'static str {
        match self.result {
            0 => "ACCEPTED",
            1 => "TEMPORARILY_REJECTED",
            2 => "DENIED",
            3 => "UNSUPPORTED",
            4 => "FAILED",
            5 => "IN_PROGRESS",
            6 => "CANCELLED",
            _ => "UNKNOWN",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CommandLong {
    pub command: u16,
    pub params: [f32; 7],
    pub target_system: u8,
    pub target_component: u8,
    pub confirmation: u8,
}
impl CommandLong {
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(33);
        for p in &self.params {
            put_f32(&mut out, *p);
        }
        out.extend_from_slice(&self.command.to_le_bytes());
        out.extend_from_slice(&[self.target_system, self.target_component, self.confirmation]);
        out
    }
    pub fn decode(p: &[u8]) -> Option<Self> {
        let mut params = [0f32; 7];
        for (i, slot) in params.iter_mut().enumerate() {
            *slot = f32_at(p, i * 4)?;
        }
        Some(Self {
            command: u16_at(p, 28)?,
            params,
            target_system: u8_at(p, 30)?,
            target_component: u8_at(p, 31)?,
            confirmation: u8_at(p, 32)?,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SetMode {
    pub custom_mode: u32,
    pub target_system: u8,
    pub base_mode: u8,
}
impl SetMode {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            custom_mode: u32_at(p, 0)?,
            target_system: u8_at(p, 4)?,
            base_mode: u8_at(p, 5)?,
        })
    }
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = self.custom_mode.to_le_bytes().to_vec();
        out.extend_from_slice(&[self.target_system, self.base_mode]);
        out
    }
}

// ---------------------------------------------------------------- mission protocol
/// MISSION_COUNT (44): announces the item count of an upload *or* download.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MissionCount {
    pub count: u16,
    pub target_system: u8,
    pub target_component: u8,
    /// MAV_MISSION_TYPE: 0 = mission, 1 = fence, 2 = rally (extension field).
    pub mission_type: u8,
}
impl MissionCount {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            count: u16_at(p, 0)?,
            target_system: u8_at(p, 2)?,
            target_component: u8_at(p, 3)?,
            mission_type: u8_at(p, 4).unwrap_or(0),
        })
    }
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = self.count.to_le_bytes().to_vec();
        out.extend_from_slice(&[self.target_system, self.target_component, self.mission_type]);
        out
    }
}

/// MISSION_REQUEST_LIST (43): GCS asks the vehicle for its stored mission.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MissionRequestList {
    pub target_system: u8,
    pub target_component: u8,
    pub mission_type: u8,
}
impl MissionRequestList {
    pub fn encode_payload(&self) -> Vec<u8> {
        vec![self.target_system, self.target_component, self.mission_type]
    }
}

// ---------------------------------------------------------------- parameter protocol
/// MAVLink parameter types (MAV_PARAM_TYPE).
pub const PARAM_TYPE_UINT8: u8 = 1;
pub const PARAM_TYPE_INT8: u8 = 2;
pub const PARAM_TYPE_UINT16: u8 = 3;
pub const PARAM_TYPE_INT16: u8 = 4;
pub const PARAM_TYPE_UINT32: u8 = 5;
pub const PARAM_TYPE_INT32: u8 = 6;
pub const PARAM_TYPE_REAL32: u8 = 9;

/// PARAM_VALUE (22): one streamed parameter from the FMU.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamValue {
    pub param_id: String,
    /// Raw 4-byte union bits (interpret via `param_type`).
    pub value_bits: u32,
    pub param_count: u16,
    pub param_index: u16,
    pub param_type: u8,
}
impl ParamValue {
    pub fn decode(p: &[u8]) -> Option<Self> {
        // Wire: param_value union f32@0, param_count u16@4, param_index u16@6,
        // param_id char[16]@8, param_type u8@24.
        Some(Self {
            param_id: str_at(p, 8, 16),
            value_bits: u32_at(p, 0)?,
            param_count: u16_at(p, 4)?,
            param_index: u16_at(p, 6)?,
            param_type: u8_at(p, 24)?,
        })
    }
    pub fn value_f32(&self) -> f32 {
        f32::from_bits(self.value_bits)
    }
    pub fn value_i32(&self) -> i32 {
        self.value_bits as i32
    }
    pub fn value_u32(&self) -> u32 {
        self.value_bits
    }
}

/// PARAM_REQUEST_LIST (21): ask the FMU to stream its whole parameter list.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ParamRequestList {
    pub target_system: u8,
    pub target_component: u8,
}
impl ParamRequestList {
    pub fn encode_payload(&self) -> Vec<u8> {
        vec![self.target_system, self.target_component]
    }
}

/// PARAM_SET (23): write one parameter on the FMU.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamSet {
    pub param_id: String,
    pub value_bits: u32,
    pub param_type: u8,
    pub target_system: u8,
    pub target_component: u8,
}
impl ParamSet {
    pub fn encode_payload(&self) -> Vec<u8> {
        // Wire: param_value union@0, target_system@4, target_component@5,
        // param_id char[16]@6, param_type@22.
        let mut out = self.value_bits.to_le_bytes().to_vec();
        out.extend_from_slice(&[self.target_system, self.target_component]);
        let mut id = self.param_id.as_bytes().to_vec();
        id.resize(16, 0);
        out.extend_from_slice(&id[..16]);
        out.push(self.param_type);
        out
    }
    pub fn float(param_id: &str, value: f32, target_system: u8, target_component: u8) -> Self {
        Self {
            param_id: param_id.to_string(),
            value_bits: value.to_bits(),
            param_type: PARAM_TYPE_REAL32,
            target_system,
            target_component,
        }
    }
    pub fn int(param_id: &str, value: i32, target_system: u8, target_component: u8) -> Self {
        Self {
            param_id: param_id.to_string(),
            value_bits: value as u32,
            param_type: PARAM_TYPE_INT32,
            target_system,
            target_component,
        }
    }
}

/// MISSION_REQUEST (40) and MISSION_REQUEST_INT (51) share the same payload:
/// the vehicle asks the GCS for one mission item by sequence number.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MissionRequest {
    pub seq: u16,
    pub target_system: u8,
    pub target_component: u8,
}
impl MissionRequest {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            seq: u16_at(p, 0)?,
            target_system: u8_at(p, 2)?,
            target_component: u8_at(p, 3)?,
        })
    }
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = self.seq.to_le_bytes().to_vec();
        out.extend_from_slice(&[self.target_system, self.target_component, 0]);
        out
    }
}

/// MISSION_ITEM_INT (73): one uploaded mission item with 1e7-scaled
/// latitude/longitude (int32) and altitude in metres (float).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MissionItemInt {
    pub param1: f32,
    pub param2: f32,
    pub param3: f32,
    pub param4: f32,
    pub x: i32,
    pub y: i32,
    pub z: f32,
    pub seq: u16,
    pub command: u16,
    pub target_system: u8,
    pub target_component: u8,
    pub frame: u8,
    pub current: u8,
    pub autocontinue: u8,
}
impl MissionItemInt {
    /// A plain GLOBAL_RELATIVE_ALT_INT waypoint at seq.
    pub fn waypoint(
        seq: u16,
        lat: f64,
        lng: f64,
        alt_m: f64,
        target_system: u8,
        target_component: u8,
    ) -> Self {
        Self {
            param1: 0.0,
            param2: 0.0,
            param3: 0.0,
            param4: 0.0,
            x: (lat * 1e7).round() as i32,
            y: (lng * 1e7).round() as i32,
            z: alt_m as f32,
            seq,
            command: MAV_CMD_NAV_WAYPOINT,
            target_system,
            target_component,
            frame: MAV_FRAME_GLOBAL_RELATIVE_ALT_INT,
            current: 0,
            autocontinue: 1,
        }
    }
    pub fn lat(&self) -> f64 {
        self.x as f64 / 1e7
    }
    pub fn lng(&self) -> f64 {
        self.y as f64 / 1e7
    }

    /// Convert a legacy float MISSION_ITEM into the INT representation.
    pub fn from_float(it: &MissionItem) -> Self {
        Self {
            param1: it.param1,
            param2: it.param2,
            param3: it.param3,
            param4: it.param4,
            x: (it.x as f64 * 1e7).round() as i32,
            y: (it.y as f64 * 1e7).round() as i32,
            z: it.z,
            seq: it.seq,
            command: it.command,
            target_system: it.target_system,
            target_component: it.target_component,
            frame: it.frame,
            current: it.current,
            autocontinue: it.autocontinue,
        }
    }

    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            param1: f32_at(p, 0)?,
            param2: f32_at(p, 4)?,
            param3: f32_at(p, 8)?,
            param4: f32_at(p, 12)?,
            x: i32_at(p, 16)?,
            y: i32_at(p, 20)?,
            z: f32_at(p, 24)?,
            seq: u16_at(p, 28)?,
            command: u16_at(p, 30)?,
            target_system: u8_at(p, 32)?,
            target_component: u8_at(p, 33)?,
            frame: u8_at(p, 34)?,
            current: u8_at(p, 35)?,
            autocontinue: u8_at(p, 36)?,
        })
    }
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(38);
        for v in [self.param1, self.param2, self.param3, self.param4] {
            put_f32(&mut out, v);
        }
        out.extend_from_slice(&self.x.to_le_bytes());
        out.extend_from_slice(&self.y.to_le_bytes());
        put_f32(&mut out, self.z);
        out.extend_from_slice(&self.seq.to_le_bytes());
        out.extend_from_slice(&self.command.to_le_bytes());
        out.extend_from_slice(&[
            self.target_system,
            self.target_component,
            self.frame,
            self.current,
            self.autocontinue,
        ]);
        out.push(0); // mission_type extension = 0
        out
    }
}

/// MISSION_ITEM (39): the MAVLink 1 / float variant of MISSION_ITEM_INT.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MissionItem {
    pub param1: f32,
    pub param2: f32,
    pub param3: f32,
    pub param4: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub seq: u16,
    pub command: u16,
    pub target_system: u8,
    pub target_component: u8,
    pub frame: u8,
    pub current: u8,
    pub autocontinue: u8,
}
impl MissionItem {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            param1: f32_at(p, 0)?,
            param2: f32_at(p, 4)?,
            param3: f32_at(p, 8)?,
            param4: f32_at(p, 12)?,
            x: f32_at(p, 16)?,
            y: f32_at(p, 20)?,
            z: f32_at(p, 24)?,
            seq: u16_at(p, 28)?,
            command: u16_at(p, 30)?,
            target_system: u8_at(p, 32)?,
            target_component: u8_at(p, 33)?,
            frame: u8_at(p, 34)?,
            current: u8_at(p, 35)?,
            autocontinue: u8_at(p, 36)?,
        })
    }
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(38);
        for v in [
            self.param1,
            self.param2,
            self.param3,
            self.param4,
            self.x,
            self.y,
            self.z,
        ] {
            put_f32(&mut out, v);
        }
        out.extend_from_slice(&self.seq.to_le_bytes());
        out.extend_from_slice(&self.command.to_le_bytes());
        out.extend_from_slice(&[
            self.target_system,
            self.target_component,
            self.frame,
            self.current,
            self.autocontinue,
        ]);
        out.push(0); // mission_type extension = 0
        out
    }
}

/// MISSION_ACK (47): the vehicle's final verdict on an upload.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MissionAck {
    pub target_system: u8,
    pub target_component: u8,
    pub ack_type: u8,
}
impl MissionAck {
    pub fn decode(p: &[u8]) -> Option<Self> {
        Some(Self {
            target_system: u8_at(p, 0)?,
            target_component: u8_at(p, 1)?,
            ack_type: u8_at(p, 2)?,
        })
    }
    pub fn encode_payload(&self) -> Vec<u8> {
        vec![self.target_system, self.target_component, self.ack_type, 0]
    }
    pub fn result_label(&self) -> &'static str {
        mission_result_label(self.ack_type)
    }
}

// ---------------------------------------------------------------- events
#[derive(Debug, Clone, PartialEq)]
pub enum MavEvent {
    Heartbeat(Heartbeat),
    Gps(GpsRawInt),
    Attitude(Attitude),
    GlobalPosition(GlobalPositionInt),
    VfrHud(VfrHud),
    Battery(BatteryStatus),
    SysStatus(SysStatus),
    MissionCurrent(u16),
    CommandAck(CommandAck),
    /// Vehicle asked for one mission item (upload exchange).
    MissionRequest {
        seq: u16,
        wants_int: bool,
    },
    /// Vehicle finished a mission exchange with its verdict.
    MissionAck(MissionAck),
    AutopilotVersion(AutopilotVersion),
    ServoOutput(ServoOutputRaw),
    MountOrientation(MountOrientation),
    GimbalAttitude(GimbalDeviceAttitudeStatus),
    GimbalInfo(GimbalDeviceInformation),
    GimbalManagerInfo(GimbalManagerInformation),
    CameraInfo(CameraInformation),
    VideoStreamInfo(VideoStreamInformation),
    ActuatorOutput(ActuatorOutputStatus),
    MissionCount(MissionCount),
    MissionItemInt(MissionItemInt),
    MissionItem(MissionItem),
    ParamValue(ParamValue),
    ScaledImu(ScaledImu),
    EkfStatus(EkfStatusReport),
}

// ---------------------------------------------------------------- vehicle state
/// One discovered MAVLink component on the vehicle bus (from its HEARTBEAT).
/// Payload-bus devices (camera/gimbal/servo) appear here as they announce.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ComponentInfo {
    pub sysid: u8,
    pub compid: u8,
    pub mav_type: u8,
    pub autopilot: u8,
    pub custom_mode: u32,
    pub armed: bool,
}

/// Accumulates decoded messages into the latest known vehicle state.
/// Every field is `Option`: absent means the vehicle has not reported it.
#[derive(Debug, Clone, Default)]
pub struct MavState {
    pub sysid: u8,
    pub autopilot: u8,
    pub mav_type: u8,
    pub custom_mode: u32,
    pub armed: Option<bool>,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub altitude_msl: Option<f64>,
    pub relative_altitude: Option<f64>,
    pub heading: Option<f64>,
    pub pitch: Option<f64>,
    pub roll: Option<f64>,
    pub yaw: Option<f64>,
    pub ground_speed: Option<f64>,
    pub air_speed: Option<f64>,
    pub vertical_speed: Option<f64>,
    pub throttle: Option<u16>,
    pub gps_fix: Option<i32>,
    pub satellites: Option<i32>,
    pub eph: Option<f64>,
    pub battery_pct: Option<f64>,
    pub voltage_v: Option<f64>,
    pub current_a: Option<f64>,
    pub battery_temp: Option<f64>,
    // Smart-battery (BMU) detail from BATTERY_STATUS extensions.
    pub battery_id: Option<u8>,
    pub battery_function: Option<u8>,
    pub battery_type: Option<u8>,
    pub battery_cells_v: Option<Vec<f64>>,
    pub battery_charge_state: Option<u8>,
    pub battery_time_remaining_s: Option<i32>,
    pub battery_consumed_mah: Option<i32>,
    pub battery_energy_consumed: Option<i32>,
    pub battery_fault_bitmask: Option<u32>,
    pub battery_mode: Option<u8>,
    // FMU identity + sensor health (SYS_STATUS / AUTOPILOT_VERSION).
    pub sensors_present: Option<u32>,
    pub sensors_enabled: Option<u32>,
    pub sensors_health: Option<u32>,
    pub sensors_present_ext: Option<u32>,
    pub sensors_enabled_ext: Option<u32>,
    pub sensors_health_ext: Option<u32>,
    /// Discovered components keyed by (sysid, compid) — payload-bus inventory.
    pub components: std::collections::BTreeMap<(u8, u8), ComponentInfo>,
    /// FMU parameters collected via the parameter protocol (name → value).
    pub params: std::collections::HashMap<String, ParamValue>,
    // Raw IMU + EKF health (SCALED_IMU / EKF_STATUS_REPORT).
    pub imu_accel_ms2: Option<[f64; 3]>,
    pub imu_gyro_rad_s: Option<[f64; 3]>,
    pub imu_mag_gauss: Option<[f64; 3]>,
    pub imu_temperature_c: Option<f64>,
    pub ekf: Option<EkfStatusReport>,
    pub board_version: Option<u32>,
    pub autopilot_uid: Option<u64>,
    pub flight_sw_version: Option<u32>,
    pub autopilot_capabilities: Option<u64>,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    // Payload bus state (cameras, gimbals, actuators).
    pub servo_outputs_us: Option<[u16; 16]>,
    pub servo_port: Option<u8>,
    pub actuator_outputs: Option<Vec<f32>>,
    pub actuator_active_mask: Option<u32>,
    pub gimbal_roll_deg: Option<f64>,
    pub gimbal_pitch_deg: Option<f64>,
    pub gimbal_yaw_deg: Option<f64>,
    pub gimbal_flags: Option<u16>,
    pub gimbal_failure_flags: Option<u32>,
    pub gimbal_info: Option<GimbalDeviceInformation>,
    pub gimbal_manager_info: Option<GimbalManagerInformation>,
    pub camera_info: Option<CameraInformation>,
    pub video_stream_info: Option<VideoStreamInformation>,
    pub mission_seq: Option<u16>,
    /// Last `time_boot_ms` seen, used as a monotonic sample sequence.
    pub last_boot_ms: Option<u32>,
}

impl MavState {
    /// Apply one frame; returns the decoded event when the message is one we
    /// understand. Frames with unknown ids are ignored (they are still
    /// forwarded by the bridge if needed).
    pub fn apply(&mut self, f: &Frame) -> Option<MavEvent> {
        let ev = match f.msgid {
            MSG_HEARTBEAT => {
                let hb = Heartbeat::decode(&f.payload)?;
                self.sysid = f.sysid;
                self.autopilot = hb.autopilot;
                self.mav_type = hb.mav_type;
                self.custom_mode = hb.custom_mode;
                self.armed = Some(hb.armed());
                self.components.insert(
                    (f.sysid, f.compid),
                    ComponentInfo {
                        sysid: f.sysid,
                        compid: f.compid,
                        mav_type: hb.mav_type,
                        autopilot: hb.autopilot,
                        custom_mode: hb.custom_mode,
                        armed: hb.armed(),
                    },
                );
                MavEvent::Heartbeat(hb)
            }
            MSG_GPS_RAW_INT => {
                let g = GpsRawInt::decode(&f.payload)?;
                if g.fix_type >= 2 {
                    self.lat = Some(g.lat_deg);
                    self.lng = Some(g.lon_deg);
                    self.altitude_msl = Some(g.alt_m);
                }
                self.gps_fix = Some(g.fix_type as i32);
                self.satellites = Some(g.satellites as i32);
                self.eph = Some(g.eph_m);
                MavEvent::Gps(g)
            }
            MSG_ATTITUDE => {
                let a = Attitude::decode(&f.payload)?;
                self.last_boot_ms = Some(a.time_boot_ms);
                self.roll = Some(a.roll_deg);
                self.pitch = Some(a.pitch_deg);
                self.yaw = Some(a.yaw_deg);
                MavEvent::Attitude(a)
            }
            MSG_GLOBAL_POSITION_INT => {
                let g = GlobalPositionInt::decode(&f.payload)?;
                self.last_boot_ms = Some(g.time_boot_ms);
                if g.lat_deg.abs() > 0.0001 || g.lon_deg.abs() > 0.0001 {
                    self.lat = Some(g.lat_deg);
                    self.lng = Some(g.lon_deg);
                }
                self.altitude_msl = Some(g.alt_m);
                self.relative_altitude = Some(g.relative_alt_m);
                self.vertical_speed = Some(-g.vz_ms); // NED vz down → positive climb
                let hs = (g.vx_ms * g.vx_ms + g.vy_ms * g.vy_ms).sqrt();
                self.ground_speed = Some(hs);
                if let Some(h) = g.heading_deg {
                    self.heading = Some(h);
                }
                MavEvent::GlobalPosition(g)
            }
            MSG_VFR_HUD => {
                let v = VfrHud::decode(&f.payload)?;
                self.ground_speed = Some(v.groundspeed);
                self.air_speed = Some(v.airspeed);
                self.heading = Some(v.heading_deg);
                self.throttle = Some(v.throttle);
                self.vertical_speed = Some(v.climb_ms);
                MavEvent::VfrHud(v)
            }
            MSG_BATTERY_STATUS => {
                let b = BatteryStatus::decode(&f.payload)?;
                if b.voltage_v > 0.0 {
                    self.voltage_v = Some(b.voltage_v);
                }
                self.current_a = Some(b.current_a);
                self.battery_temp = Some(b.temperature_c);
                if b.remaining_pct.is_some() {
                    self.battery_pct = b.remaining_pct;
                }
                self.battery_id = Some(b.id);
                self.battery_function = Some(b.battery_function);
                self.battery_type = Some(b.battery_type);
                let cells = b.cell_voltages_v();
                if !cells.is_empty() {
                    self.battery_cells_v = Some(cells);
                }
                self.battery_charge_state = Some(b.charge_state);
                self.battery_time_remaining_s = Some(b.time_remaining_s);
                self.battery_consumed_mah = Some(b.current_consumed_mah);
                self.battery_energy_consumed = Some(b.energy_consumed);
                self.battery_fault_bitmask = Some(b.fault_bitmask);
                self.battery_mode = Some(b.mode);
                MavEvent::Battery(b)
            }
            MSG_SYS_STATUS => {
                let s = SysStatus::decode(&f.payload)?;
                if s.voltage_v > 0.0 {
                    self.voltage_v = Some(s.voltage_v);
                }
                if s.current_a.abs() < 200.0 {
                    self.current_a = Some(s.current_a);
                }
                if s.remaining_pct.is_some() {
                    self.battery_pct = s.remaining_pct;
                }
                self.sensors_present = Some(s.sensors_present);
                self.sensors_enabled = Some(s.sensors_enabled);
                self.sensors_health = Some(s.sensors_health);
                self.sensors_present_ext = s.sensors_present_ext;
                self.sensors_enabled_ext = s.sensors_enabled_ext;
                self.sensors_health_ext = s.sensors_health_ext;
                MavEvent::SysStatus(s)
            }
            MSG_MISSION_CURRENT => {
                let seq = u16_at(&f.payload, 0)?;
                self.mission_seq = Some(seq);
                MavEvent::MissionCurrent(seq)
            }
            MSG_MISSION_REQUEST | MSG_MISSION_REQUEST_INT => {
                let r = MissionRequest::decode(&f.payload)?;
                MavEvent::MissionRequest {
                    seq: r.seq,
                    wants_int: f.msgid == MSG_MISSION_REQUEST_INT,
                }
            }
            MSG_MISSION_ACK => MavEvent::MissionAck(MissionAck::decode(&f.payload)?),
            MSG_AUTOPILOT_VERSION => {
                let v = AutopilotVersion::decode(&f.payload)?;
                self.board_version = Some(v.board_version);
                self.autopilot_uid = Some(v.uid);
                self.flight_sw_version = Some(v.flight_sw_version);
                self.autopilot_capabilities = Some(v.capabilities);
                self.vendor_id = Some(v.vendor_id);
                self.product_id = Some(v.product_id);
                MavEvent::AutopilotVersion(v)
            }
            MSG_SERVO_OUTPUT_RAW => {
                let s = ServoOutputRaw::decode(&f.payload)?;
                self.servo_outputs_us = Some(s.servo_us);
                self.servo_port = Some(s.port);
                MavEvent::ServoOutput(s)
            }
            MSG_MOUNT_ORIENTATION => {
                let m = MountOrientation::decode(&f.payload)?;
                self.gimbal_roll_deg = Some(m.roll_deg);
                self.gimbal_pitch_deg = Some(m.pitch_deg);
                self.gimbal_yaw_deg = Some(m.yaw_deg);
                MavEvent::MountOrientation(m)
            }
            MSG_GIMBAL_DEVICE_ATTITUDE_STATUS => {
                let g = GimbalDeviceAttitudeStatus::decode(&f.payload)?;
                let (roll, pitch, yaw) = g.euler_deg();
                self.gimbal_roll_deg = Some(roll);
                self.gimbal_pitch_deg = Some(pitch);
                self.gimbal_yaw_deg = Some(yaw);
                self.gimbal_flags = Some(g.flags);
                self.gimbal_failure_flags = Some(g.failure_flags);
                MavEvent::GimbalAttitude(g)
            }
            MSG_GIMBAL_DEVICE_INFORMATION => {
                let g = GimbalDeviceInformation::decode(&f.payload)?;
                self.gimbal_info = Some(g.clone());
                MavEvent::GimbalInfo(g)
            }
            MSG_GIMBAL_MANAGER_INFORMATION => {
                let g = GimbalManagerInformation::decode(&f.payload)?;
                self.gimbal_manager_info = Some(g);
                MavEvent::GimbalManagerInfo(g)
            }
            MSG_CAMERA_INFORMATION => {
                let c = CameraInformation::decode(&f.payload)?;
                self.camera_info = Some(c.clone());
                MavEvent::CameraInfo(c)
            }
            MSG_VIDEO_STREAM_INFORMATION => {
                let v = VideoStreamInformation::decode(&f.payload)?;
                self.video_stream_info = Some(v.clone());
                MavEvent::VideoStreamInfo(v)
            }
            MSG_ACTUATOR_OUTPUT_STATUS => {
                let a = ActuatorOutputStatus::decode(&f.payload)?;
                self.actuator_outputs = Some(a.actuator.to_vec());
                self.actuator_active_mask = Some(a.active);
                MavEvent::ActuatorOutput(a)
            }
            MSG_MISSION_COUNT => MavEvent::MissionCount(MissionCount::decode(&f.payload)?),
            MSG_MISSION_ITEM_INT => MavEvent::MissionItemInt(MissionItemInt::decode(&f.payload)?),
            MSG_MISSION_ITEM => MavEvent::MissionItem(MissionItem::decode(&f.payload)?),
            MSG_PARAM_VALUE => {
                let pv = ParamValue::decode(&f.payload)?;
                if !pv.param_id.is_empty() {
                    self.params.insert(pv.param_id.clone(), pv.clone());
                }
                MavEvent::ParamValue(pv)
            }
            MSG_SCALED_IMU => {
                let imu = ScaledImu::decode(&f.payload)?;
                self.imu_accel_ms2 = Some(imu.accel_ms2);
                self.imu_gyro_rad_s = Some(imu.gyro_rad_s);
                self.imu_mag_gauss = Some(imu.mag_gauss);
                self.imu_temperature_c = Some(imu.temperature_c);
                MavEvent::ScaledImu(imu)
            }
            MSG_EKF_STATUS_REPORT => {
                let ekf = EkfStatusReport::decode(&f.payload)?;
                self.ekf = Some(ekf);
                MavEvent::EkfStatus(ekf)
            }
            MSG_COMMAND_ACK => MavEvent::CommandAck(CommandAck::decode(&f.payload)?),
            _ => return None,
        };
        Some(ev)
    }

    pub fn has_position(&self) -> bool {
        self.lat.is_some() && self.lng.is_some()
    }

    /// Human-readable flight mode from HEARTBEAT custom_mode, following the
    /// PX4 and ArduPilot conventions.
    pub fn flight_mode(&self) -> Option<String> {
        if self.armed.is_none() && self.custom_mode == 0 {
            return None;
        }
        Some(match self.autopilot {
            AUTOPILOT_PX4 => {
                let main = self.custom_mode >> 16;
                let sub = self.custom_mode & 0xFFFF;
                let base = match main {
                    1 => "MANUAL",
                    2 => "ALTCTL",
                    3 => "POSCTL",
                    4 => "AUTO",
                    5 => "ACRO",
                    6 => "OFFBOARD",
                    7 => "STABILIZED",
                    8 => "RATTITUDE",
                    _ => return Some(format!("PX4 MODE {main}")),
                };
                if main == 4 {
                    let sub = match sub {
                        1 => "READY",
                        2 => "TAKEOFF",
                        3 => "LOITER",
                        4 => "MISSION",
                        5 => "RTL",
                        6 => "LAND",
                        8 => "FOLLOW",
                        _ => "AUTO",
                    };
                    format!("{base}·{sub}")
                } else {
                    base.to_string()
                }
            }
            AUTOPILOT_ARDUPILOT => {
                let m = self.custom_mode;
                let name = match self.mav_type {
                    // Fixed-wing, flapping-wing and VTOL/QuadPlane airframes.
                    1 | 16 | 19 | 20 | 21 => match m {
                        0 => "MANUAL",
                        1 => "CIRCLE",
                        2 => "STABILIZE",
                        3 => "TRAINING",
                        4 => "ACRO",
                        5 => "FBWA",
                        6 => "FBWB",
                        7 => "CRUISE",
                        10 => "AUTO",
                        11 => "RTL",
                        12 => "LOITER",
                        15 => "GUIDED",
                        17 => "QSTABILIZE",
                        19 => "QLOITER",
                        21 => "QLAND",
                        22 => "QHOVER",
                        _ => return Some(format!("APM MODE {m}")),
                    },
                    // Ground rover / boat.
                    10 | 11 => match m {
                        0 => "MANUAL",
                        1 => "ACRO",
                        2 => "STEERING",
                        3 => "HOLD",
                        4 => "LOITER",
                        5 => "FOLLOW",
                        6 => "SIMPLE",
                        7 => "DOCK",
                        10 => "AUTO",
                        11 => "RTL",
                        12 => "SMART_RTL",
                        15 => "GUIDED",
                        _ => return Some(format!("APM MODE {m}")),
                    },
                    // Copter and everything else (ArduCopter numbering).
                    _ => match m {
                        0 => "STABILIZE",
                        1 => "ACRO",
                        2 => "ALT_HOLD",
                        3 => "AUTO",
                        4 => "GUIDED",
                        5 => "LOITER",
                        6 => "RTL",
                        7 => "CIRCLE",
                        9 => "LAND",
                        11 => "DRIFT",
                        13 => "SPORT",
                        14 => "FLIP",
                        15 => "AUTOTUNE",
                        16 => "POSHOLD",
                        17 => "BRAKE",
                        18 => "THROW",
                        20 => "GUIDED_NO_GPS",
                        21 => "SMART_RTL",
                        22 => "FLOWHOLD",
                        23 => "FOLLOW",
                        24 => "ZIGZAG",
                        _ => return Some(format!("APM MODE {m}")),
                    },
                };
                name.to_string()
            }
            _ => format!("MODE {}", self.custom_mode),
        })
    }
}

// ---------------------------------------------------------------- command encoding
/// Map a platform command type to a MAVLink command (id + params).
/// Returns `None` when the command cannot be expressed in MAVLink.
pub fn command_for(ctype: &str, payload: &serde_json::Value) -> Option<(u16, [f32; 7])> {
    let f = |k: &str| payload.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
    let lat = f("lat").or_else(|| f("latitude"));
    let lng = f("lng").or_else(|| f("lon")).or_else(|| f("longitude"));
    let alt = f("altitude").or_else(|| f("alt")).unwrap_or(30.0);
    match ctype {
        "ARM" => Some((
            MAV_CMD_COMPONENT_ARM_DISARM,
            [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        )),
        "DISARM" => Some((
            MAV_CMD_COMPONENT_ARM_DISARM,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        )),
        "TAKEOFF" => Some((
            MAV_CMD_NAV_TAKEOFF,
            [
                0.0,
                0.0,
                0.0,
                0.0,
                lat.unwrap_or(0.0),
                lng.unwrap_or(0.0),
                alt,
            ],
        )),
        "LAND" => Some((
            MAV_CMD_NAV_LAND,
            [
                0.0,
                0.0,
                0.0,
                0.0,
                lat.unwrap_or(0.0),
                lng.unwrap_or(0.0),
                0.0,
            ],
        )),
        "RETURN_TO_HOME" => Some((MAV_CMD_NAV_RETURN_TO_LAUNCH, [0.0; 7])),
        "HOLD" => Some((MAV_CMD_NAV_LOITER_UNLIM, [0.0; 7])),
        "GOTO" => Some((
            MAV_CMD_DO_REPOSITION,
            [-1.0, 0.0, 0.0, 0.0, lat?, lng?, alt],
        )),
        "MISSION_START" => Some((MAV_CMD_MISSION_START, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])),
        "MISSION_PAUSE" => Some((
            MAV_CMD_DO_PAUSE_CONTINUE,
            [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        )),
        "MISSION_RESUME" => Some((
            MAV_CMD_DO_PAUSE_CONTINUE,
            [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        )),
        // --- payload bus: cameras ---
        "CAMERA" | "CAMERA_START" => Some((
            MAV_CMD_IMAGE_START_CAPTURE,
            [
                f("interval_s").or_else(|| f("interval")).unwrap_or(0.0),
                f("count").unwrap_or(0.0),
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            ],
        )),
        "CAMERA_STOP" => Some((MAV_CMD_IMAGE_STOP_CAPTURE, [0.0; 7])),
        "VIDEO_START" => Some((
            MAV_CMD_VIDEO_START_CAPTURE,
            [f("stream_id").unwrap_or(0.0), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        )),
        "VIDEO_STOP" => Some((
            MAV_CMD_VIDEO_STOP_CAPTURE,
            [f("stream_id").unwrap_or(0.0), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        )),
        "CAMERA_TRIGGER" => Some((
            MAV_CMD_DO_TRIGGER_CONTROL,
            [f("enabled").unwrap_or(1.0), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        )),
        "REQUEST_CAMERA_INFO" => Some((MAV_CMD_REQUEST_CAMERA_INFORMATION, [0.0; 7])),
        "REQUEST_VIDEO_INFO" => Some((
            MAV_CMD_REQUEST_MESSAGE,
            [
                MSG_VIDEO_STREAM_INFORMATION as f32,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            ],
        )),
        "REQUEST_MESSAGE" => Some((
            MAV_CMD_REQUEST_MESSAGE,
            [f("message_id")?, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        )),
        // --- payload bus: gimbals / mounts ---
        // DO_MOUNT_CONTROL params: pitch, roll, yaw, yaw_absolute (1 = earth frame).
        "GIMBAL_POINT" => Some((
            MAV_CMD_DO_MOUNT_CONTROL,
            [
                f("pitch_deg").or_else(|| f("pitch")).unwrap_or(0.0),
                f("roll_deg").or_else(|| f("roll")).unwrap_or(0.0),
                f("yaw_deg").or_else(|| f("yaw")).unwrap_or(0.0),
                f("yaw_absolute").unwrap_or(1.0),
                0.0,
                0.0,
                0.0,
            ],
        )),
        "GIMBAL_HOME" => Some((
            MAV_CMD_DO_MOUNT_CONTROL,
            [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        )),
        // --- payload bus: actuators / grippers ---
        "ACTUATOR_SET" => Some((
            MAV_CMD_DO_SET_SERVO,
            [
                f("instance")?,
                f("pwm_us").or_else(|| f("pwm"))?,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            ],
        )),
        "ACTUATOR_REPEAT" => Some((
            MAV_CMD_DO_REPEAT_SERVO,
            [
                f("instance")?,
                f("pwm_us").or_else(|| f("pwm"))?,
                f("count").unwrap_or(0.0),
                f("period_ms").unwrap_or(500.0),
                0.0,
                0.0,
                0.0,
            ],
        )),
        "GRIPPER" => Some((
            MAV_CMD_DO_GRIPPER,
            [
                f("action").unwrap_or(1.0),
                f("gripper_id").unwrap_or(1.0),
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            ],
        )),
        // --- FMU mode ---
        "SET_MODE" => {
            let (base, custom) = if let Some(cm) = f("custom_mode") {
                (f("base_mode").unwrap_or(1.0), cm)
            } else if let Some(name) = payload.get("mode").and_then(|v| v.as_str()) {
                let main = match name.to_uppercase().as_str() {
                    "MANUAL" => 1.0,
                    "ALTCTL" => 2.0,
                    "POSCTL" => 3.0,
                    "AUTO" => 4.0,
                    "ACRO" => 5.0,
                    "OFFBOARD" => 6.0,
                    "STABILIZED" => 7.0,
                    "RATTITUDE" => 8.0,
                    _ => return None,
                };
                let sub = f("submode").unwrap_or(0.0);
                (1.0, main * 65536.0 + sub)
            } else if let Some(bm) = f("base_mode") {
                (bm, 0.0)
            } else {
                return None;
            };
            Some((MAV_CMD_DO_SET_MODE, [base, custom, 0.0, 0.0, 0.0, 0.0, 0.0]))
        }
        _ => None,
    }
}

/// ArduPilot SET_MODE (DO_SET_MODE) parameters: param1 = base mode,
/// param2 = ArduPilot custom_mode (the vehicle's mode number directly,
/// unlike PX4's packed main<<16 encoding).
pub fn ardupilot_set_mode_params(payload: &serde_json::Value, vehicle: &str) -> Option<[f32; 7]> {
    let f = |k: &str| payload.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
    if let Some(cm) = f("custom_mode") {
        return Some([f("base_mode").unwrap_or(1.0), cm, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    if let Some(name) = payload.get("mode").and_then(|v| v.as_str()) {
        let n = crate::ardupilot::mode_for_name(vehicle, name)?;
        return Some([1.0, n as f32, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    if let Some(bm) = f("base_mode") {
        return Some([bm, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    None
}

/// Build a COMMAND_LONG frame addressed to a vehicle.
pub fn command_long_frame(
    sysid: u8,
    compid: u8,
    seq: u8,
    command: u16,
    params: [f32; 7],
    confirmation: u8,
) -> Frame {
    let cl = CommandLong {
        command,
        params,
        target_system: sysid,
        target_component: compid,
        confirmation,
    };
    Frame::new_v2(255, 190, seq, MSG_COMMAND_LONG, cl.encode_payload())
}

// ---------------------------------------------------------------- mission upload frames
/// MISSION_COUNT frame (mission_type 0 = mission, 1 = fence, 2 = rally).
pub fn mission_count_frame(
    seq: u8,
    target_system: u8,
    target_component: u8,
    count: u16,
    mission_type: u8,
) -> Frame {
    let mc = MissionCount {
        count,
        target_system,
        target_component,
        mission_type,
    };
    Frame::new_v2(255, 190, seq, MSG_MISSION_COUNT, mc.encode_payload())
}

/// MISSION_REQUEST_LIST frame: ask the vehicle for its stored mission.
pub fn mission_request_list_frame(
    seq: u8,
    target_system: u8,
    target_component: u8,
    mission_type: u8,
) -> Frame {
    let rl = MissionRequestList {
        target_system,
        target_component,
        mission_type,
    };
    Frame::new_v2(255, 190, seq, MSG_MISSION_REQUEST_LIST, rl.encode_payload())
}

/// MISSION_REQUEST[_INT] frame: ask the vehicle for one item (download).
pub fn mission_request_frame(
    seq: u8,
    target_system: u8,
    target_component: u8,
    item_seq: u16,
    int: bool,
) -> Frame {
    let r = MissionRequest {
        seq: item_seq,
        target_system,
        target_component,
    };
    let msgid = if int {
        MSG_MISSION_REQUEST_INT
    } else {
        MSG_MISSION_REQUEST
    };
    Frame::new_v2(255, 190, seq, msgid, r.encode_payload())
}

/// PARAM_REQUEST_LIST frame: ask the FMU to stream all parameters.
pub fn param_request_list_frame(seq: u8, target_system: u8, target_component: u8) -> Frame {
    let rl = ParamRequestList {
        target_system,
        target_component,
    };
    Frame::new_v2(255, 190, seq, MSG_PARAM_REQUEST_LIST, rl.encode_payload())
}

/// PARAM_SET frame: write one FMU parameter.
pub fn param_set_frame(seq: u8, set: &ParamSet) -> Frame {
    Frame::new_v2(255, 190, seq, MSG_PARAM_SET, set.encode_payload())
}

pub fn mission_ack_frame(seq: u8, target_system: u8, target_component: u8, result: u8) -> Frame {
    let ma = MissionAck {
        target_system,
        target_component,
        ack_type: result,
    };
    Frame::new_v2(255, 190, seq, MSG_MISSION_ACK, ma.encode_payload())
}

pub fn mission_item_int_frame(seq: u8, item: &MissionItemInt) -> Frame {
    Frame::new_v2(255, 190, seq, MSG_MISSION_ITEM_INT, item.encode_payload())
}

/// MISSION_ITEM (float variant) for vehicles that request items with the
/// legacy MISSION_REQUEST message instead of MISSION_REQUEST_INT.
pub fn mission_item_frame(seq: u8, item: &MissionItemInt) -> Frame {
    let mi = MissionItem {
        param1: item.param1,
        param2: item.param2,
        param3: item.param3,
        param4: item.param4,
        x: item.lat() as f32,
        y: item.lng() as f32,
        z: item.z,
        seq: item.seq,
        command: item.command,
        target_system: item.target_system,
        target_component: item.target_component,
        frame: MAV_FRAME_GLOBAL_RELATIVE_ALT,
        current: item.current,
        autocontinue: item.autocontinue,
    };
    Frame::new_v2(255, 190, seq, MSG_MISSION_ITEM, mi.encode_payload())
}

// ---------------------------------------------------------------- mission upload state machine
/// One instruction for the caller driving the exchange.
#[derive(Debug, Clone, PartialEq)]
pub enum MissionUploadStep {
    /// Send MISSION_COUNT with this item count.
    SendCount { count: u16 },
    /// Send the mission item at `seq` (MISSION_ITEM_INT when `int`).
    SendItem { seq: u16, int: bool },
    /// Send MISSION_ACK (the exchange is over).
    SendAck { result: u8 },
    /// The exchange finished (accepted or failed).
    Finished {
        accepted: bool,
        result: u8,
        reason: String,
    },
    /// Nothing to do.
    Wait,
}

/// GCS side of a MAVLink mission upload exchange:
/// MISSION_COUNT → (MISSION_REQUEST[_INT] → MISSION_ITEM[_INT]) × N → MISSION_ACK.
/// Pure state machine: the caller owns the transport, sequence numbers and
/// timeout clock (`on_timeout` decides when to retransmit).
#[derive(Debug)]
pub struct MissionUpload {
    items: Vec<MissionItemInt>,
    target_system: u8,
    target_component: u8,
    mission_type: u8,
    last_request: Option<(u16, bool)>,
    retries: u8,
    max_retries: u8,
    outcome: Option<(bool, u8, String)>,
}

impl MissionUpload {
    pub fn new(items: Vec<MissionItemInt>, target_system: u8, target_component: u8) -> Self {
        let mut items = items;
        for (i, it) in items.iter_mut().enumerate() {
            it.seq = i as u16;
        }
        Self {
            items,
            target_system,
            target_component,
            mission_type: 0,
            last_request: None,
            retries: 0,
            max_retries: 3,
            outcome: None,
        }
    }

    pub fn max_retries(mut self, n: u8) -> Self {
        self.max_retries = n;
        self
    }
    /// MAV_MISSION_TYPE: 0 = mission (default), 1 = fence, 2 = rally.
    pub fn with_mission_type(mut self, t: u8) -> Self {
        self.mission_type = t;
        self
    }
    pub fn mission_type(&self) -> u8 {
        self.mission_type
    }
    pub fn count(&self) -> u16 {
        self.items.len() as u16
    }
    pub fn target_system(&self) -> u8 {
        self.target_system
    }
    pub fn target_component(&self) -> u8 {
        self.target_component
    }
    pub fn item(&self, seq: u16) -> Option<&MissionItemInt> {
        self.items.get(seq as usize)
    }
    pub fn is_finished(&self) -> bool {
        self.outcome.is_some()
    }
    pub fn outcome(&self) -> Option<&(bool, u8, String)> {
        self.outcome.as_ref()
    }

    fn finish(&mut self, accepted: bool, result: u8, reason: String) -> MissionUploadStep {
        self.outcome = Some((accepted, result, reason.clone()));
        MissionUploadStep::Finished {
            accepted,
            result,
            reason,
        }
    }

    /// Kick off the exchange.
    pub fn begin(&mut self) -> MissionUploadStep {
        if self.items.is_empty() {
            return self.finish(false, MAV_MISSION_ERROR, "mission has no items".into());
        }
        MissionUploadStep::SendCount {
            count: self.count(),
        }
    }

    /// Feed one decoded vehicle event.
    pub fn on_event(&mut self, ev: &MavEvent) -> MissionUploadStep {
        if self.outcome.is_some() {
            return MissionUploadStep::Wait;
        }
        match ev {
            MavEvent::MissionRequest { seq, wants_int } => {
                if *seq as usize >= self.items.len() {
                    let reason = format!("vehicle requested invalid sequence {seq}");
                    self.outcome = Some((false, MAV_MISSION_INVALID_SEQUENCE, reason));
                    return MissionUploadStep::SendAck {
                        result: MAV_MISSION_INVALID_SEQUENCE,
                    };
                }
                self.last_request = Some((*seq, *wants_int));
                self.retries = 0;
                MissionUploadStep::SendItem {
                    seq: *seq,
                    int: *wants_int,
                }
            }
            MavEvent::MissionAck(ack) => {
                let accepted = ack.ack_type == MAV_MISSION_ACCEPTED;
                self.finish(accepted, ack.ack_type, ack.result_label().to_string())
            }
            _ => MissionUploadStep::Wait,
        }
    }

    /// Called when the expected response did not arrive in time: retransmit
    /// the last frame, or give up after `max_retries`.
    pub fn on_timeout(&mut self) -> MissionUploadStep {
        if self.outcome.is_some() {
            return MissionUploadStep::Wait;
        }
        if self.retries >= self.max_retries {
            return self.finish(false, 255, "timed out waiting for vehicle".into());
        }
        self.retries += 1;
        match self.last_request {
            Some((seq, int)) => MissionUploadStep::SendItem { seq, int },
            None => MissionUploadStep::SendCount {
                count: self.count(),
            },
        }
    }
}

// ---------------------------------------------------------------- mission download state machine
/// One instruction for the caller driving a mission download.
#[derive(Debug, Clone, PartialEq)]
pub enum MissionDownloadStep {
    /// Send MISSION_REQUEST_LIST.
    SendRequestList,
    /// Ask for item `seq` (MISSION_REQUEST_INT when `int`).
    SendRequest {
        seq: u16,
        int: bool,
    },
    /// Send MISSION_ACK with the download verdict.
    SendAck {
        result: u8,
    },
    /// Exchange finished; `items` holds everything received (may be partial).
    Finished {
        accepted: bool,
        result: u8,
        reason: String,
        items: Vec<MissionItemInt>,
    },
    Wait,
}

/// GCS side of a MAVLink mission download:
/// MISSION_REQUEST_LIST → MISSION_COUNT → (MISSION_REQUEST_INT →
/// MISSION_ITEM_INT) × N → MISSION_ACK.
#[derive(Debug)]
pub struct MissionDownload {
    target_system: u8,
    target_component: u8,
    mission_type: u8,
    expected: Option<u16>,
    awaiting: u16,
    items: Vec<MissionItemInt>,
    retries: u8,
    max_retries: u8,
    outcome: Option<(bool, u8, String)>,
}

impl MissionDownload {
    pub fn new(target_system: u8, target_component: u8) -> Self {
        Self {
            target_system,
            target_component,
            mission_type: 0,
            expected: None,
            awaiting: 0,
            items: Vec::new(),
            retries: 0,
            max_retries: 3,
            outcome: None,
        }
    }
    pub fn with_mission_type(mut self, t: u8) -> Self {
        self.mission_type = t;
        self
    }
    pub fn max_retries(mut self, n: u8) -> Self {
        self.max_retries = n;
        self
    }
    pub fn target_system(&self) -> u8 {
        self.target_system
    }
    pub fn target_component(&self) -> u8 {
        self.target_component
    }
    pub fn mission_type(&self) -> u8 {
        self.mission_type
    }
    pub fn expected(&self) -> Option<u16> {
        self.expected
    }
    pub fn is_finished(&self) -> bool {
        self.outcome.is_some()
    }

    /// Received items sorted by sequence.
    pub fn items(&self) -> Vec<MissionItemInt> {
        let mut v = self.items.clone();
        v.sort_by_key(|i| i.seq);
        v
    }

    pub fn begin(&mut self) -> MissionDownloadStep {
        MissionDownloadStep::SendRequestList
    }

    fn finish(&mut self, accepted: bool, result: u8, reason: String) -> MissionDownloadStep {
        self.outcome = Some((accepted, result, reason.clone()));
        MissionDownloadStep::Finished {
            accepted,
            result,
            reason,
            items: self.items(),
        }
    }

    fn store(&mut self, item: MissionItemInt) {
        if let Some(slot) = self.items.iter_mut().find(|i| i.seq == item.seq) {
            *slot = item;
        } else {
            self.items.push(item);
        }
    }

    fn on_item(&mut self, item: MissionItemInt) -> MissionDownloadStep {
        let seq = item.seq;
        self.store(item);
        self.awaiting = seq + 1;
        self.retries = 0;
        match self.expected {
            Some(total) if self.awaiting >= total => {
                let reason = format!("downloaded {total} items");
                self.outcome = Some((true, MAV_MISSION_ACCEPTED, reason));
                MissionDownloadStep::SendAck {
                    result: MAV_MISSION_ACCEPTED,
                }
            }
            Some(_) => MissionDownloadStep::SendRequest {
                seq: self.awaiting,
                int: true,
            },
            None => MissionDownloadStep::Wait,
        }
    }

    pub fn on_event(&mut self, ev: &MavEvent) -> MissionDownloadStep {
        if self.outcome.is_some() {
            return MissionDownloadStep::Wait;
        }
        match ev {
            MavEvent::MissionCount(mc) => {
                self.expected = Some(mc.count);
                self.retries = 0;
                if mc.count == 0 {
                    self.finish(
                        true,
                        MAV_MISSION_ACCEPTED,
                        "vehicle mission is empty".into(),
                    )
                } else {
                    // Ask for the first missing item (not necessarily seq 0 on retry).
                    MissionDownloadStep::SendRequest {
                        seq: self.awaiting,
                        int: true,
                    }
                }
            }
            MavEvent::MissionItemInt(item) => self.on_item(*item),
            MavEvent::MissionItem(item) => self.on_item(MissionItemInt::from_float(item)),
            MavEvent::MissionAck(ack) => {
                if ack.ack_type == MAV_MISSION_ACCEPTED {
                    self.finish(true, MAV_MISSION_ACCEPTED, "ACCEPTED".into())
                } else {
                    self.finish(false, ack.ack_type, ack.result_label().to_string())
                }
            }
            _ => MissionDownloadStep::Wait,
        }
    }

    pub fn on_timeout(&mut self) -> MissionDownloadStep {
        if self.outcome.is_some() {
            return MissionDownloadStep::Wait;
        }
        if self.retries >= self.max_retries {
            return self.finish(false, 255, "timed out waiting for vehicle".into());
        }
        self.retries += 1;
        match self.expected {
            Some(_) => MissionDownloadStep::SendRequest {
                seq: self.awaiting,
                int: true,
            },
            None => MissionDownloadStep::SendRequestList,
        }
    }
}

// ---------------------------------------------------------------- tests
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_known_answer() {
        // Standard CRC-16/MCRF4XX check value.
        assert_eq!(crc_calculate(b"123456789"), 0x6F91);
    }

    #[test]
    fn heartbeat_v2_roundtrip() {
        let hb = Heartbeat {
            custom_mode: 40_000,
            mav_type: 2,
            autopilot: AUTOPILOT_ARDUPILOT,
            base_mode: 0x80 | 0x01,
            system_status: 4,
            mavlink_version: 3,
        };
        let frame = Frame::new_v2(1, 1, 7, MSG_HEARTBEAT, hb.encode());
        let mut parser = Parser::new();
        let out = parser.push(&frame.encode());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].crc_checked, Some(true));
        assert_eq!(out[0].msgid, MSG_HEARTBEAT);
        assert_eq!(Heartbeat::decode(&out[0].payload).unwrap(), hb);
        assert!(out[0].payload.len() == 9);
    }

    #[test]
    fn heartbeat_v1_roundtrip() {
        let hb = Heartbeat {
            custom_mode: 3,
            mav_type: 2,
            autopilot: AUTOPILOT_ARDUPILOT,
            base_mode: 0x81,
            system_status: 4,
            mavlink_version: 3,
        };
        let frame = Frame::new_v1(1, 1, 9, MSG_HEARTBEAT, hb.encode());
        let mut parser = Parser::new();
        let out = parser.push(&frame.encode());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].version, 1);
        assert_eq!(Heartbeat::decode(&out[0].payload).unwrap(), hb);
    }

    #[test]
    fn parser_resyncs_garbage_and_split_frames() {
        let hb = Heartbeat {
            custom_mode: 1,
            mav_type: 2,
            autopilot: 3,
            base_mode: 0,
            system_status: 4,
            mavlink_version: 3,
        };
        let bytes = Frame::new_v2(1, 1, 0, MSG_HEARTBEAT, hb.encode()).encode();
        let mut parser = Parser::new();
        // Garbage that includes a false magic byte, then the frame one byte at a time.
        let mut out = parser.push(&[0x00, 0xFD, 0x42, 0xFF]);
        assert!(out.is_empty());
        for b in &bytes {
            out.extend(parser.push(&[*b]));
        }
        assert_eq!(out.len(), 1, "exactly one frame after resync");
        assert_eq!(Heartbeat::decode(&out[0].payload).unwrap(), hb);
    }

    #[test]
    fn corrupt_payload_is_rejected() {
        let hb = Heartbeat {
            custom_mode: 5,
            mav_type: 2,
            autopilot: 3,
            base_mode: 0x80,
            system_status: 4,
            mavlink_version: 3,
        };
        let mut bytes = Frame::new_v2(1, 1, 0, MSG_HEARTBEAT, hb.encode()).encode();
        bytes[12] ^= 0xFF; // flip a payload byte, keep length intact
        let mut parser = Parser::new();
        assert!(parser.push(&bytes).is_empty());
    }

    #[test]
    fn state_accumulates_from_frames() {
        let mut state = MavState::default();
        let mut p = Parser::new();

        // HEARTBEAT: armed, AUTO mode
        let hb = Heartbeat {
            custom_mode: 3,
            mav_type: 2,
            autopilot: AUTOPILOT_ARDUPILOT,
            base_mode: 0x80,
            system_status: 4,
            mavlink_version: 3,
        };
        for f in p.push(&Frame::new_v2(1, 1, 0, MSG_HEARTBEAT, hb.encode()).encode()) {
            state.apply(&f);
        }
        assert_eq!(state.armed, Some(true));
        assert_eq!(state.flight_mode().as_deref(), Some("AUTO"));

        // GPS_RAW_INT
        let mut gps = Vec::new();
        gps.extend_from_slice(&1_000_000u64.to_le_bytes());
        gps.extend_from_slice(&515_074_000i32.to_le_bytes());
        gps.extend_from_slice(&(-1_278_000i32).to_le_bytes());
        gps.extend_from_slice(&45_000i32.to_le_bytes());
        gps.extend_from_slice(&150u16.to_le_bytes());
        gps.extend_from_slice(&200u16.to_le_bytes());
        gps.extend_from_slice(&350u16.to_le_bytes());
        gps.extend_from_slice(&9000u16.to_le_bytes());
        gps.extend_from_slice(&[3, 14]);
        for f in p.push(&Frame::new_v2(1, 1, 1, MSG_GPS_RAW_INT, gps).encode()) {
            state.apply(&f);
        }
        assert!((state.lat.unwrap() - 51.5074).abs() < 1e-6);
        assert!((state.lng.unwrap() + 0.1278).abs() < 1e-6);
        assert_eq!(state.satellites, Some(14));
        assert_eq!(state.gps_fix, Some(3));
        assert!((state.eph.unwrap() - 1.5).abs() < 1e-9);

        // ATTITUDE (radians)
        let mut att = Vec::new();
        att.extend_from_slice(&500u32.to_le_bytes());
        att.extend_from_slice(&(10f32.to_radians()).to_le_bytes());
        att.extend_from_slice(&(5f32.to_radians()).to_le_bytes());
        att.extend_from_slice(&(90f32.to_radians()).to_le_bytes());
        att.extend_from_slice(&[0u8; 12]);
        for f in p.push(&Frame::new_v2(1, 1, 2, MSG_ATTITUDE, att).encode()) {
            state.apply(&f);
        }
        assert!((state.roll.unwrap() - 10.0).abs() < 1e-4);
        assert!((state.pitch.unwrap() - 5.0).abs() < 1e-4);
        assert!((state.yaw.unwrap() - 90.0).abs() < 1e-4);

        // BATTERY_STATUS: 16.2 V pack, 12.3 A, 76% remaining, 31.5 °C
        let mut bat = vec![0u8; 36];
        bat[8..10].copy_from_slice(&3150i16.to_le_bytes());
        bat[10..12].copy_from_slice(&16_200u16.to_le_bytes());
        bat[30..32].copy_from_slice(&1230i16.to_le_bytes());
        bat[32] = 0;
        bat[35] = 76;
        for f in p.push(&Frame::new_v2(1, 1, 3, MSG_BATTERY_STATUS, bat).encode()) {
            state.apply(&f);
        }
        assert!((state.voltage_v.unwrap() - 16.2).abs() < 1e-9);
        assert!((state.current_a.unwrap() - 12.3).abs() < 1e-9);
        assert_eq!(state.battery_pct, Some(76.0));
        assert!((state.battery_temp.unwrap() - 31.5).abs() < 1e-9);
    }

    #[test]
    fn command_long_maps_and_encodes() {
        let (cmd, params) = command_for("ARM", &serde_json::json!({})).unwrap();
        assert_eq!(cmd, MAV_CMD_COMPONENT_ARM_DISARM);
        assert_eq!(params[0], 1.0);

        let (cmd, params) = command_for(
            "GOTO",
            &serde_json::json!({"lat": 51.5, "lng": -0.12, "altitude": 42.0}),
        )
        .unwrap();
        assert_eq!(cmd, MAV_CMD_DO_REPOSITION);
        assert!((params[4] - 51.5).abs() < 1e-4);
        assert!((params[5] + 0.12).abs() < 1e-4);
        assert!((params[6] - 42.0).abs() < 1e-5);

        let frame = command_long_frame(1, 1, 4, cmd, params, 0);
        let mut p = Parser::new();
        let out = p.push(&frame.encode());
        assert_eq!(out.len(), 1);
        let cl = CommandLong::decode(&out[0].payload).unwrap();
        assert_eq!(cl.command, MAV_CMD_DO_REPOSITION);
        assert_eq!(cl.target_system, 1);
    }

    #[test]
    fn command_ack_decodes() {
        let mut ack = Vec::new();
        ack.extend_from_slice(&400u16.to_le_bytes());
        ack.push(0); // ACCEPTED
        ack.push(100);
        ack.extend_from_slice(&0i32.to_le_bytes());
        ack.extend_from_slice(&[1, 1]);
        let ca = CommandAck::decode(&ack).unwrap();
        assert_eq!(ca.command, 400);
        assert_eq!(ca.result_label(), "ACCEPTED");
    }

    #[test]
    fn mission_count_and_ack_roundtrip() {
        let mut p = Parser::new();
        let out = p.push(&mission_count_frame(0, 2, 1, 7, 0).encode());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].crc_checked, Some(true));
        let mc = MissionCount::decode(&out[0].payload).unwrap();
        assert_eq!((mc.count, mc.target_system, mc.target_component), (7, 2, 1));

        let out = p.push(&mission_ack_frame(1, 2, 1, MAV_MISSION_NO_SPACE).encode());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].crc_checked, Some(true));
        let ma = MissionAck::decode(&out[0].payload).unwrap();
        assert_eq!(ma.ack_type, MAV_MISSION_NO_SPACE);
        assert_eq!(ma.result_label(), "NO_SPACE");
    }

    #[test]
    fn mission_item_int_and_float_roundtrip() {
        let item = MissionItemInt::waypoint(3, 51.5074, -0.1278, 42.5, 1, 1);

        let mut p = Parser::new();
        let out = p.push(&mission_item_int_frame(0, &item).encode());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].crc_checked, Some(true));
        let decoded = MissionItemInt::decode(&out[0].payload).unwrap();
        assert_eq!(decoded.seq, 3);
        assert_eq!(decoded.command, MAV_CMD_NAV_WAYPOINT);
        assert_eq!(decoded.frame, MAV_FRAME_GLOBAL_RELATIVE_ALT_INT);
        assert_eq!(decoded.autocontinue, 1);
        assert!((decoded.lat() - 51.5074).abs() < 1e-6);
        assert!((decoded.lng() + 0.1278).abs() < 1e-6);
        assert!((decoded.z - 42.5).abs() < 1e-5);

        // Legacy float variant keeps the same coordinates within float precision.
        let out = p.push(&mission_item_frame(1, &item).encode());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].msgid, MSG_MISSION_ITEM);
        assert_eq!(out[0].crc_checked, Some(true));
        let mi = MissionItem::decode(&out[0].payload).unwrap();
        assert_eq!(mi.seq, 3);
        assert!((mi.x as f64 - 51.5074).abs() < 1e-5);
        assert!((mi.y as f64 + 0.1278).abs() < 1e-5);
        assert!((mi.z - 42.5).abs() < 1e-4);
    }

    #[test]
    fn mission_request_event_from_both_variants() {
        let mut state = MavState::default();
        let mut p = Parser::new();
        let req = MissionRequest {
            seq: 2,
            target_system: 1,
            target_component: 1,
        };

        let f = p.push(&Frame::new_v2(1, 1, 0, MSG_MISSION_REQUEST, req.encode_payload()).encode());
        assert_eq!(
            state.apply(&f[0]),
            Some(MavEvent::MissionRequest {
                seq: 2,
                wants_int: false
            })
        );

        let f =
            p.push(&Frame::new_v2(1, 1, 1, MSG_MISSION_REQUEST_INT, req.encode_payload()).encode());
        assert_eq!(
            state.apply(&f[0]),
            Some(MavEvent::MissionRequest {
                seq: 2,
                wants_int: true
            })
        );
    }

    #[test]
    fn mission_ack_event_decodes() {
        let mut state = MavState::default();
        let mut p = Parser::new();
        let ack = MissionAck {
            target_system: 1,
            target_component: 1,
            ack_type: MAV_MISSION_DENIED,
        };
        let f = p.push(&mission_ack_frame(0, 1, 1, ack.ack_type).encode());
        assert_eq!(state.apply(&f[0]), Some(MavEvent::MissionAck(ack)));
    }

    #[test]
    fn mission_upload_exchange_retries_and_completes() {
        let items = vec![
            MissionItemInt::waypoint(0, 51.5, -0.12, 50.0, 1, 1),
            MissionItemInt::waypoint(1, 51.51, -0.11, 60.0, 1, 1),
        ];
        let mut up = MissionUpload::new(items, 1, 1).max_retries(2);
        assert_eq!(up.begin(), MissionUploadStep::SendCount { count: 2 });
        assert_eq!(
            up.on_event(&MavEvent::MissionRequest {
                seq: 0,
                wants_int: true
            }),
            MissionUploadStep::SendItem { seq: 0, int: true }
        );
        // Lost item: timeout retransmits the same one.
        assert_eq!(
            up.on_timeout(),
            MissionUploadStep::SendItem { seq: 0, int: true }
        );
        // Next request resets the retry budget and uses the requested flavour.
        assert_eq!(
            up.on_event(&MavEvent::MissionRequest {
                seq: 1,
                wants_int: false
            }),
            MissionUploadStep::SendItem { seq: 1, int: false }
        );
        let ack = MissionAck {
            target_system: 1,
            target_component: 1,
            ack_type: MAV_MISSION_ACCEPTED,
        };
        assert_eq!(
            up.on_event(&MavEvent::MissionAck(ack)),
            MissionUploadStep::Finished {
                accepted: true,
                result: MAV_MISSION_ACCEPTED,
                reason: "ACCEPTED".into()
            }
        );
        assert!(up.is_finished());
        assert_eq!(up.on_timeout(), MissionUploadStep::Wait);
    }

    #[test]
    fn mission_upload_times_out_after_max_retries() {
        let mut up =
            MissionUpload::new(vec![MissionItemInt::waypoint(0, 1.0, 2.0, 3.0, 1, 1)], 1, 1)
                .max_retries(1);
        assert_eq!(up.begin(), MissionUploadStep::SendCount { count: 1 });
        // No response at all: retransmit count once, then give up.
        assert_eq!(up.on_timeout(), MissionUploadStep::SendCount { count: 1 });
        assert!(matches!(
            up.on_timeout(),
            MissionUploadStep::Finished {
                accepted: false,
                result: 255,
                ..
            }
        ));
        assert!(up.is_finished());
    }

    #[test]
    fn mission_upload_full_exchange_delivers_every_item() {
        let items = (0..5u16)
            .map(|i| {
                MissionItemInt::waypoint(i, 51.5 + i as f64 * 0.001, -0.12, 50.0 + i as f64, 1, 1)
            })
            .collect();
        let mut up = MissionUpload::new(items, 1, 1);
        // GCS opens with MISSION_COUNT.
        assert_eq!(up.begin(), MissionUploadStep::SendCount { count: 5 });
        // Vehicle requests every item in order (alternating INT/legacy), then ACKs.
        let mut delivered = Vec::new();
        for seq in 0..5u16 {
            let step = up.on_event(&MavEvent::MissionRequest {
                seq,
                wants_int: seq % 2 == 0,
            });
            assert!(matches!(step, MissionUploadStep::SendItem { seq: s, .. } if s == seq));
            delivered.push(seq);
        }
        assert_eq!(delivered, vec![0, 1, 2, 3, 4]);
        let ack = MissionAck {
            target_system: 1,
            target_component: 1,
            ack_type: MAV_MISSION_ACCEPTED,
        };
        assert_eq!(
            up.on_event(&MavEvent::MissionAck(ack)),
            MissionUploadStep::Finished {
                accepted: true,
                result: MAV_MISSION_ACCEPTED,
                reason: "ACCEPTED".into()
            }
        );
    }

    #[test]
    fn mission_upload_rejects_invalid_sequence() {
        let mut up =
            MissionUpload::new(vec![MissionItemInt::waypoint(0, 1.0, 2.0, 3.0, 1, 1)], 1, 1);
        assert_eq!(up.begin(), MissionUploadStep::SendCount { count: 1 });
        assert_eq!(
            up.on_event(&MavEvent::MissionRequest {
                seq: 9,
                wants_int: true
            }),
            MissionUploadStep::SendAck {
                result: MAV_MISSION_INVALID_SEQUENCE
            }
        );
        assert!(up.is_finished());
    }

    #[test]
    fn sys_status_sensor_bitfields_decode() {
        // present=0x7F (gyro/accel/mag/baro/gps+flow...), enabled=0x3D, health=0x3C:
        // gyro (bit0) enabled but unhealthy.
        let mut p = vec![0u8; 31];
        p[0..4].copy_from_slice(&0x7Fu32.to_le_bytes());
        p[4..8].copy_from_slice(&0x3Du32.to_le_bytes());
        p[8..12].copy_from_slice(&0x3Cu32.to_le_bytes());
        p[12..14].copy_from_slice(&250u16.to_le_bytes()); // load
        p[14..16].copy_from_slice(&16_800u16.to_le_bytes()); // 16.8 V
        p[16..18].copy_from_slice(&1230i16.to_le_bytes()); // 12.3 A
        p[30] = 76;
        let s = SysStatus::decode(&p).unwrap();
        assert_eq!(s.sensors_present, 0x7F);
        assert_eq!(s.degraded_sensors(), 0x1);
        assert!((s.voltage_v - 16.8).abs() < 1e-9);
        assert_eq!(s.remaining_pct, Some(76.0));
    }

    #[test]
    fn battery_status_extended_smart_battery_decode() {
        // Full 54-byte frame: 6S pack ~4.1 V/cell, discharging, 1800 s left, no faults.
        let mut p = vec![0u8; 54];
        p[0..4].copy_from_slice(&54_000i32.to_le_bytes()); // current_consumed mAh
        p[4..8].copy_from_slice(&1200i32.to_le_bytes()); // energy_consumed
        p[8..10].copy_from_slice(&3100i16.to_le_bytes()); // 31 C
        for i in 0..6 {
            p[10 + i * 2..12 + i * 2].copy_from_slice(&4100u16.to_le_bytes());
        }
        p[30..32].copy_from_slice(&1500i16.to_le_bytes()); // 15 A
        p[32] = 1; // battery id
        p[33] = 2; // propulsion
        p[34] = 1; // LiPo
        p[35] = 62; // remaining %
        p[36..40].copy_from_slice(&1800i32.to_le_bytes()); // time_remaining s
        p[40] = 8; // DISCHARGING
        p[49] = 0; // mode
        p[50..54].copy_from_slice(&0u32.to_le_bytes()); // fault_bitmask
        let b = BatteryStatus::decode(&p).unwrap();
        assert_eq!(b.battery_type, 1);
        assert_eq!(b.cell_voltages_v().len(), 6);
        assert!((b.voltage_v - 24.6).abs() < 1e-9);
        assert_eq!(b.time_remaining_s, 1800);
        assert_eq!(b.charge_state_label(), "DISCHARGING");
        assert_eq!(b.current_consumed_mah, 54_000);
        assert_eq!(b.fault_bitmask, 0);

        // Truncated (base-only) frame: extensions default instead of failing.
        let short = BatteryStatus::decode(&p[..36]).unwrap();
        assert_eq!(short.time_remaining_s, -1);
        assert_eq!(short.fault_bitmask, 0);
    }

    #[test]
    fn autopilot_version_and_servo_decode() {
        let mut p = vec![0u8; 36];
        p[0..8].copy_from_slice(&0x1234u64.to_le_bytes()); // capabilities
        p[8..16].copy_from_slice(&0xDEAD_BEEF_CAFEu64.to_le_bytes()); // uid
        p[16..20].copy_from_slice(&0x01020304u32.to_le_bytes()); // flight sw
        p[28..32].copy_from_slice(&50u32.to_le_bytes()); // board version
        p[32..34].copy_from_slice(&42u16.to_le_bytes()); // vendor
        let v = AutopilotVersion::decode(&p).unwrap();
        assert_eq!(v.board_version, 50);
        assert_eq!(v.uid, 0xDEAD_BEEF_CAFE);
        assert_eq!(v.vendor_id, 42);

        // SERVO_OUTPUT_RAW: time u32@0, servo1..8 u16@4, port@20, servo9..16 ext@21.
        let mut s = vec![0u8; 37];
        s[4..6].copy_from_slice(&1500u16.to_le_bytes());
        s[20] = 2; // AUX port
        s[21..23].copy_from_slice(&1900u16.to_le_bytes()); // servo9
        let out = ServoOutputRaw::decode(&s).unwrap();
        assert_eq!(out.servo_us[0], 1500);
        assert_eq!(out.servo_us[8], 1900);
        assert_eq!(out.port, 2);
    }

    #[test]
    fn gimbal_camera_actuator_messages_decode() {
        let mut state = MavState::default();
        let mut parser = Parser::new();

        // MOUNT_ORIENTATION (radians)
        let mut m = vec![0u8; 16];
        m[4..8].copy_from_slice(&0f32.to_le_bytes());
        m[8..12].copy_from_slice(&(-0.5f32).to_le_bytes());
        m[12..16].copy_from_slice(&(std::f32::consts::PI).to_le_bytes());
        let f = parser.push(&Frame::new_v2(1, 154, 0, MSG_MOUNT_ORIENTATION, m).encode());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].crc_checked, Some(true));
        assert!(matches!(
            state.apply(&f[0]),
            Some(MavEvent::MountOrientation(_))
        ));
        assert!((state.gimbal_pitch_deg.unwrap() + 28.6479).abs() < 0.01);

        // GIMBAL_DEVICE_ATTITUDE_STATUS with identity quaternion -> (0,0,0)
        let mut g = vec![0u8; 40];
        g[4..8].copy_from_slice(&1.0f32.to_le_bytes()); // q w
        let f =
            parser.push(&Frame::new_v2(1, 154, 1, MSG_GIMBAL_DEVICE_ATTITUDE_STATUS, g).encode());
        assert_eq!(f[0].crc_checked, Some(true));
        let ev = state.apply(&f[0]).unwrap();
        match ev {
            MavEvent::GimbalAttitude(a) => {
                let (r, pi, y) = a.euler_deg();
                assert!(r.abs() < 1e-6 && pi.abs() < 1e-6 && y.abs() < 1e-6);
            }
            other => panic!("unexpected event {other:?}"),
        }

        // CAMERA_INFORMATION
        let mut c = vec![0u8; 235];
        c[30..37].copy_from_slice(b"TestCam");
        c[62..68].copy_from_slice(b"ModelX");
        c[8..12].copy_from_slice(&8.8f32.to_le_bytes());
        c[24..26].copy_from_slice(&1920u16.to_le_bytes());
        c[26..28].copy_from_slice(&1080u16.to_le_bytes());
        let f = parser.push(&Frame::new_v2(1, 100, 2, MSG_CAMERA_INFORMATION, c).encode());
        assert_eq!(f[0].crc_checked, Some(true));
        assert!(matches!(state.apply(&f[0]), Some(MavEvent::CameraInfo(_))));
        let cam = state.camera_info.as_ref().unwrap();
        assert_eq!(cam.vendor_name, "TestCam");
        assert_eq!((cam.resolution_h, cam.resolution_v), (1920, 1080));
        assert!((cam.focal_length_mm - 8.8).abs() < 1e-4);

        // ACTUATOR_OUTPUT_STATUS
        let mut a = vec![0u8; 140];
        a[8..12].copy_from_slice(&0b11u32.to_le_bytes()); // active mask
        a[12..16].copy_from_slice(&0.5f32.to_le_bytes());
        a[16..20].copy_from_slice(&(-0.25f32).to_le_bytes());
        let f = parser.push(&Frame::new_v2(1, 1, 3, MSG_ACTUATOR_OUTPUT_STATUS, a).encode());
        assert_eq!(f[0].crc_checked, Some(true));
        assert!(matches!(
            state.apply(&f[0]),
            Some(MavEvent::ActuatorOutput(_))
        ));
        assert_eq!(state.actuator_active_mask, Some(0b11));
        assert!((state.actuator_outputs.unwrap()[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn payload_and_mode_commands_map() {
        let (cmd, p) = command_for(
            "GIMBAL_POINT",
            &serde_json::json!({"pitch_deg": -45, "yaw_deg": 90}),
        )
        .unwrap();
        assert_eq!(cmd, MAV_CMD_DO_MOUNT_CONTROL);
        assert_eq!(p[0], -45.0);
        assert_eq!(p[2], 90.0);
        assert_eq!(p[3], 1.0);

        let (cmd, p) = command_for(
            "ACTUATOR_SET",
            &serde_json::json!({"instance": 3, "pwm_us": 1750}),
        )
        .unwrap();
        assert_eq!(cmd, MAV_CMD_DO_SET_SERVO);
        assert_eq!((p[0], p[1]), (3.0, 1750.0));
        assert!(command_for("ACTUATOR_SET", &serde_json::json!({"instance": 3})).is_none());

        let (cmd, p) = command_for("VIDEO_START", &serde_json::json!({})).unwrap();
        assert_eq!(cmd, MAV_CMD_VIDEO_START_CAPTURE);
        let (cmd, _) = command_for("CAMERA_STOP", &serde_json::json!({})).unwrap();
        assert_eq!(cmd, MAV_CMD_IMAGE_STOP_CAPTURE);

        // PX4 named modes map to DO_SET_MODE custom_mode = main << 16 | sub.
        let (cmd, p) = command_for(
            "SET_MODE",
            &serde_json::json!({"mode": "AUTO", "submode": 4}),
        )
        .unwrap();
        assert_eq!(cmd, MAV_CMD_DO_SET_MODE);
        assert_eq!(p[1], 4.0 * 65536.0 + 4.0);
        assert!(command_for("SET_MODE", &serde_json::json!({})).is_none());
        let (cmd, p) =
            command_for("SET_MODE", &serde_json::json!({"custom_mode": 262148})).unwrap();
        assert_eq!((cmd, p[1]), (MAV_CMD_DO_SET_MODE, 262148.0));
    }

    #[test]
    fn param_value_decode_and_set_encode() {
        // PARAM_VALUE: bits@0 (float 1.5), count@4, index@6, id@8, type@24.
        let mut p = vec![0u8; 25];
        p[0..4].copy_from_slice(&1.5f32.to_bits().to_le_bytes());
        p[4..6].copy_from_slice(&900u16.to_le_bytes());
        p[6..8].copy_from_slice(&17u16.to_le_bytes());
        p[8..14].copy_from_slice(b"GF_MAX");
        p[24] = PARAM_TYPE_REAL32;
        let mut parser = Parser::new();
        let f = parser.push(&Frame::new_v2(1, 1, 0, MSG_PARAM_VALUE, p).encode());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].crc_checked, Some(true));
        let pv = ParamValue::decode(&f[0].payload).unwrap();
        assert_eq!(pv.param_id, "GF_MAX");
        assert!((pv.value_f32() - 1.5).abs() < 1e-6);
        assert_eq!((pv.param_count, pv.param_index), (900, 17));

        // Int param: bits reinterpret as i32.
        let set = ParamSet::int("MPC_XY_CRUISE_MS", 5, 1, 1);
        let out = set.encode_payload();
        assert_eq!(out.len(), 23);
        assert_eq!(u32::from_le_bytes(out[0..4].try_into().unwrap()), 5);
        assert_eq!(&out[6..12], b"MPC_XY");
        assert_eq!(out[22], PARAM_TYPE_INT32);

        // Round-trip a PARAM_SET frame through the parser (CRC seed 168).
        let f = parser.push(&param_set_frame(0, &set).encode());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].crc_checked, Some(true));
        assert_eq!(f[0].msgid, MSG_PARAM_SET);
    }

    #[test]
    fn mission_download_exchange_and_timeout() {
        let mut dl = MissionDownload::new(1, 1).max_retries(1);
        assert_eq!(dl.begin(), MissionDownloadStep::SendRequestList);
        // Vehicle announces 3 items; GCS asks for them in order.
        let count = MissionCount {
            count: 3,
            target_system: 255,
            target_component: 190,
            mission_type: 0,
        };
        assert_eq!(
            dl.on_event(&MavEvent::MissionCount(count)),
            MissionDownloadStep::SendRequest { seq: 0, int: true }
        );
        for seq in 0..3u16 {
            let item = MissionItemInt::waypoint(seq, 51.5, -0.12, 50.0, 1, 1);
            let step = dl.on_event(&MavEvent::MissionItemInt(item));
            if seq < 2 {
                assert_eq!(
                    step,
                    MissionDownloadStep::SendRequest {
                        seq: seq + 1,
                        int: true
                    }
                );
            } else {
                assert_eq!(
                    step,
                    MissionDownloadStep::SendAck {
                        result: MAV_MISSION_ACCEPTED
                    }
                );
            }
        }
        assert!(dl.is_finished());
        assert_eq!(dl.items().len(), 3);
        assert_eq!(dl.items()[2].seq, 2);

        // Timeout path: retransmit once, then give up.
        let mut dl2 = MissionDownload::new(1, 1).max_retries(1);
        assert_eq!(dl2.begin(), MissionDownloadStep::SendRequestList);
        assert_eq!(dl2.on_timeout(), MissionDownloadStep::SendRequestList);
        assert!(matches!(
            dl2.on_timeout(),
            MissionDownloadStep::Finished {
                accepted: false,
                result: 255,
                ..
            }
        ));

        // Empty vehicle mission finishes accepted with no items.
        let mut dl3 = MissionDownload::new(1, 1);
        let _ = dl3.begin();
        let step = dl3.on_event(&MavEvent::MissionCount(MissionCount { count: 0, ..count }));
        assert!(
            matches!(step, MissionDownloadStep::Finished { accepted: true, items, .. } if items.is_empty())
        );
    }

    #[test]
    fn components_discovered_from_heartbeats() {
        let mut state = MavState::default();
        let mut parser = Parser::new();
        // Autopilot heartbeat (PX4, comp 1) + camera heartbeat (comp 100).
        let ap = Heartbeat {
            custom_mode: 0,
            mav_type: 2,
            autopilot: AUTOPILOT_PX4,
            base_mode: 0,
            system_status: 4,
            mavlink_version: 3,
        };
        let cam = Heartbeat {
            custom_mode: 0,
            mav_type: 25,
            autopilot: 0,
            base_mode: 0,
            system_status: 4,
            mavlink_version: 3,
        };
        for f in parser.push(&Frame::new_v2(1, 1, 0, MSG_HEARTBEAT, ap.encode()).encode()) {
            state.apply(&f);
        }
        for f in parser.push(&Frame::new_v2(1, 100, 1, MSG_HEARTBEAT, cam.encode()).encode()) {
            state.apply(&f);
        }
        assert_eq!(state.components.len(), 2);
        assert_eq!(state.components[&(1, 100)].mav_type, 25);
        assert_eq!(state.components[&(1, 1)].autopilot, AUTOPILOT_PX4);
    }

    #[test]
    fn scaled_imu_and_ekf_decode() {
        // SCALED_IMU: xacc 1000 mG = 9.81 m/s², xgyro 1000 mrad/s = 1 rad/s.
        let mut p = vec![0u8; 24];
        p[4..6].copy_from_slice(&1000i16.to_le_bytes());
        p[6..8].copy_from_slice(&(-500i16).to_le_bytes());
        p[10..12].copy_from_slice(&1000i16.to_le_bytes());
        p[22..24].copy_from_slice(&2500i16.to_le_bytes()); // 25.00 C
        let mut parser = Parser::new();
        let f = parser.push(&Frame::new_v2(1, 1, 0, MSG_SCALED_IMU, p).encode());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].crc_checked, Some(true));
        let imu = ScaledImu::decode(&f[0].payload).unwrap();
        assert!((imu.accel_ms2[0] - 9.80665).abs() < 1e-9);
        assert!((imu.accel_ms2[1] + 4.9033).abs() < 1e-3);
        assert!((imu.gyro_rad_s[0] - 1.0).abs() < 1e-9);
        assert!((imu.temperature_c - 25.0).abs() < 1e-9);

        // EKF_STATUS_REPORT: flags bit0 (attitude) set => degraded.
        let mut e = vec![0u8; 26];
        e[4..8].copy_from_slice(&0.01f32.to_le_bytes());
        e[20..22].copy_from_slice(&0x1u16.to_le_bytes());
        let f = parser.push(&Frame::new_v2(1, 1, 1, MSG_EKF_STATUS_REPORT, e).encode());
        assert_eq!(f[0].crc_checked, Some(true));
        let ekf = EkfStatusReport::decode(&f[0].payload).unwrap();
        assert!(ekf.degraded());
        assert!((ekf.pos_horiz_variance - 0.01).abs() < 1e-7);
    }

    #[test]
    fn ardupilot_flight_mode_labels_and_set_mode() {
        let mk = |mav_type: u8, custom_mode: u32| {
            let mut s = MavState {
                autopilot: AUTOPILOT_ARDUPILOT,
                mav_type,
                custom_mode,
                armed: Some(true),
                ..Default::default()
            };
            s.flight_mode().unwrap()
        };
        assert_eq!(mk(2, 0), "STABILIZE"); // Copter
        assert_eq!(mk(2, 5), "LOITER");
        assert_eq!(mk(2, 21), "SMART_RTL");
        assert_eq!(mk(1, 5), "FBWA"); // Plane
        assert_eq!(mk(1, 3), "TRAINING");
        assert_eq!(mk(10, 10), "AUTO"); // Rover
        assert_eq!(mk(10, 3), "HOLD");
        assert_eq!(mk(2, 42), "APM MODE 42"); // unknown stays numeric

        // ArduPilot SET_MODE uses raw custom_mode numbers (no PX4 packing).
        let p =
            ardupilot_set_mode_params(&serde_json::json!({"mode": "ALT_HOLD"}), "Copter").unwrap();
        assert_eq!((p[0], p[1]), (1.0, 2.0));
        let p = ardupilot_set_mode_params(&serde_json::json!({"mode": "FBWB"}), "Plane").unwrap();
        assert_eq!(p[1], 6.0);
        let p =
            ardupilot_set_mode_params(&serde_json::json!({"custom_mode": 15}), "Rover").unwrap();
        assert_eq!(p[1], 15.0);
        assert!(ardupilot_set_mode_params(&serde_json::json!({"mode": "AUTO"}), "Sub").is_none());
    }
}
