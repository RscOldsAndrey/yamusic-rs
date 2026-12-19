//! Мини-режим окна: виды «карточка», «полоска» и «плеер с листами», размеры окна для каждого.

/// Размеры окна в CSS-пикселях для вида мини-панели. f32 — единица длины Slint и winit.
/// `shaded` относится к плееру с листами и ретро-плееру: свёрнутые, они занимают строку воспроизведения.
pub fn window_size(style: &str, shaded: bool) -> (f32, f32) {
    match (style, shaded) {
        ("list", false) => (360.0, 520.0),
        ("winamp", false) => (360.0, 440.0),
        ("strip", _) | ("list", true) | ("winamp", true) => (220.0, 40.0),
        _ => (400.0, 88.0),
    }
}

/// Минимальные размеры окна для вида мини-панели.
pub fn min_window_size(style: &str, shaded: bool) -> (f32, f32) {
    match (style, shaded) {
        ("list", false) => (320.0, 400.0),
        ("winamp", false) => (320.0, 240.0),
        ("strip", _) | ("list", true) | ("winamp", true) => (220.0, 40.0),
        _ => (320.0, 88.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_is_220_by_40() {
        assert_eq!(window_size("strip", false), (220.0, 40.0));
        assert_eq!(min_window_size("strip", false), (220.0, 40.0));
    }

    #[test]
    fn card_keeps_current_sizes() {
        assert_eq!(window_size("card", false), (400.0, 88.0));
        assert_eq!(min_window_size("card", false), (320.0, 88.0));
    }

    #[test]
    fn unknown_style_behaves_as_card() {
        // Вид — свободная строка: конфиг из будущей версии с новым видом не должен сломать окно.
        assert_eq!(window_size("fancy", false), (400.0, 88.0));
        assert_eq!(min_window_size("", false), (320.0, 88.0));
    }

    #[test]
    fn list_player_is_360_by_520_and_resizable() {
        // В окне помещаются шапка, вкладки и список треков; тянуть его можно и уже, и ниже.
        assert_eq!(window_size("list", false), (360.0, 520.0));
        assert_eq!(min_window_size("list", false), (320.0, 400.0));
    }

    #[test]
    fn shaded_list_player_is_the_strip() {
        // Свёрнутый плеер с листами занимает строку воспроизведения — как вид «полоска».
        assert_eq!(window_size("list", true), (220.0, 40.0));
        assert_eq!(min_window_size("list", true), (220.0, 40.0));
    }

    #[test]
    fn winamp_is_360_by_440_and_resizable() {
        // Ретро-плеер: строка заголовка, инфо-строка, спектр, перемотка и транспорт;
        // ниже он дорастает плейлистом. Тянуть можно, но так, чтобы содержимое не сжалось.
        assert_eq!(window_size("winamp", false), (360.0, 440.0));
        assert_eq!(min_window_size("winamp", false), (320.0, 240.0));
    }

    #[test]
    fn shaded_winamp_is_the_strip() {
        // Свёрнутый ретро-плеер — та же строка воспроизведения, что и у остальных видов.
        assert_eq!(window_size("winamp", true), (220.0, 40.0));
        assert_eq!(min_window_size("winamp", true), (220.0, 40.0));
    }

    #[test]
    fn shade_changes_nothing_for_other_styles() {
        // Флаг относится только к плееру с листами: карточку и полоску он не меняет.
        assert_eq!(window_size("card", true), (400.0, 88.0));
        assert_eq!(window_size("strip", true), (220.0, 40.0));
    }
}
