//! Оформление: перенос секции style из конфига в глобал Style интерфейса.

use slint::ComponentHandle;
use super::{AppWindow, Style};
use yamusic_core::config::StyleCfg;

/// hex (#RRGGBB, # можно опустить) в цвет; невалидное — None, останется цвет темы.
pub fn parse_hex(s: &str) -> Option<slint::Color> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some(slint::Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// Заливка секции style в глобал. Плотность двигает и отступы, и скругления — отдельного
/// контрола радиуса в настройках нет, а карточки при уплотнении должны сжиматься вместе с ними.
pub fn apply(ui: &AppWindow, s: &StyleCfg) {
    let st = ui.global::<Style>();
    st.set_accent(parse_hex(&s.accent).unwrap_or_default());
    st.set_radius_scale(s.density);
    st.set_density_scale(s.density);
    st.set_font_scale(s.font_scale);
}

#[cfg(test)]
mod tests {
    use super::parse_hex;
    use slint::Color;

    #[test]
    fn parses_hex_with_hash() {
        assert_eq!(parse_hex("#ff8560"), Some(Color::from_rgb_u8(0xff, 0x85, 0x60)));
    }

    #[test]
    fn parses_without_hash_and_uppercase() {
        assert_eq!(parse_hex("7C5CFF"), Some(Color::from_rgb_u8(0x7c, 0x5c, 0xff)));
    }

    #[test]
    fn rejects_garbage() {
        // Мусор в конфиге не должен ломать запуск: остаётся цвет темы.
        assert_eq!(parse_hex(""), None);
        assert_eq!(parse_hex("#7c5c"), None);
        assert_eq!(parse_hex("#zzzzzz"), None);
        assert_eq!(parse_hex("#7c5cff00"), None);
    }
}
