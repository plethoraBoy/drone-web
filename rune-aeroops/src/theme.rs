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
                bg: Color::srgb(0x040606),
                panel: Color::srgb(0x090c0c),
                panel_solid: Color::srgb(0x090c0c),
                inset: Color::srgb(0xffffff).alpha(0.028),
                inset_2: Color::srgb(0x000000).alpha(0.45),
                line: Color::srgb(0xffffff).alpha(0.16),
                line_strong: Color::srgb(0xffffff).alpha(0.28),
                text: Color::srgb(0xfdfefe),
                text_2: Color::srgb(0xf7faf9),
                text_3: Color::srgb(0xf0f4f3),
                mint: Color::srgb(0xdcffe6),
                orange: Color::srgb(0xffefdf),
                orange_2: Color::srgb(0xffd9b8),
                amber: Color::srgb(0xfff4d6),
                red: Color::srgb(0xfff0ee),
                blue: Color::srgb(0xe8f6ff),
            }
        } else {
            Self {
                bg: Color::srgb(0xf7f9f8),
                panel: Color::srgb(0xffffff),
                panel_solid: Color::srgb(0xffffff),
                inset: Color::srgb(0x0a1414).alpha(0.035),
                inset_2: Color::srgb(0x0a1414).alpha(0.06),
                line: Color::srgb(0x0a1414).alpha(0.14),
                line_strong: Color::srgb(0x0a1414).alpha(0.26),
                text: Color::srgb(0x000000),
                text_2: Color::srgb(0x030807),
                text_3: Color::srgb(0x060c0a),
                mint: Color::srgb(0x000d07),
                orange: Color::srgb(0x170900),
                orange_2: Color::srgb(0x241000),
                amber: Color::srgb(0x0f0a00),
                red: Color::srgb(0x180000),
                blue: Color::srgb(0x000b12),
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
