//! AeroOps palette: the dark control-centre look of the web console, with a
//! light variant that follows the system appearance.

use rune::Color;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub panel: Color,
    pub panel_solid: Color,
    pub inset: Color,
    pub inset_2: Color,
    pub line: Color,
    pub line_strong: Color,
    pub text: Color,
    pub text_2: Color,
    pub text_3: Color,
    pub mint: Color,
    pub orange: Color,
    pub orange_2: Color,
    pub amber: Color,
    pub red: Color,
    pub blue: Color,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                bg: Color::srgb(0x060909),
                panel: Color::srgb(0x0e1212),
                panel_solid: Color::srgb(0x0e1212),
                inset: Color::srgb(0xffffff).alpha(0.035),
                inset_2: Color::srgb(0x000000).alpha(0.28),
                line: Color::srgb(0xffffff).alpha(0.075),
                line_strong: Color::srgb(0xffffff).alpha(0.14),
                text: Color::srgb(0xe9eeee),
                text_2: Color::srgb(0xa9b5b2),
                text_3: Color::srgb(0x788582),
                mint: Color::srgb(0x93e5ab),
                orange: Color::srgb(0xff7d1f),
                orange_2: Color::srgb(0xe85f05),
                amber: Color::srgb(0xf3b54a),
                red: Color::srgb(0xff5f55),
                blue: Color::srgb(0x6cb8ff),
            }
        } else {
            Self {
                bg: Color::srgb(0xeef1f0),
                panel: Color::srgb(0xffffff),
                panel_solid: Color::srgb(0xffffff),
                inset: Color::srgb(0x0c1a1a).alpha(0.04),
                inset_2: Color::srgb(0x0c1a1a).alpha(0.05),
                line: Color::srgb(0x0c1a1a).alpha(0.1),
                line_strong: Color::srgb(0x0c1a1a).alpha(0.18),
                text: Color::srgb(0x10181a),
                text_2: Color::srgb(0x43524f),
                text_3: Color::srgb(0x62716e),
                mint: Color::srgb(0x0f8a52),
                orange: Color::srgb(0xd95f0e),
                orange_2: Color::srgb(0xb94e08),
                amber: Color::srgb(0xa86f00),
                red: Color::srgb(0xc0392b),
                blue: Color::srgb(0x1f6fb2),
            }
        }
    }

    pub fn severity(&self, severity: &str) -> Color {
        match severity.to_ascii_uppercase().as_str() {
            "CRITICAL" => self.red,
            "HIGH" => self.orange,
            "WARNING" | "MEDIUM" => self.amber,
            "INFO" | "LOW" => self.blue,
            _ => self.text_2,
        }
    }

    pub fn status(&self, status: &str) -> Color {
        match status.to_ascii_uppercase().as_str() {
            "ONLINE" | "CONNECTED" | "COMPLETED" | "ACTIVE" | "HEALTHY" | "READY" => self.mint,
            "IN_FLIGHT" | "RUNNING" | "EXECUTING" | "UPLOADING" => self.orange,
            "WARNING" | "MAINTENANCE" | "PENDING" | "DRAFT" | "DISCONNECTED" => self.amber,
            "OFFLINE" | "CRITICAL" | "FAILED" | "ERROR" | "REJECTED" | "CANCELLED" => self.red,
            "APPROVED" | "SCHEDULED" | "ACKNOWLEDGED" => self.blue,
            "RESOLVED" | "ARCHIVED" => self.text_3,
            _ => self.text_2,
        }
    }
}
