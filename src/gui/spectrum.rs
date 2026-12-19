//! Спектр ретро-плеера: поток читает отвод звука и отдаёт интерфейсу столбики анализатора.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle as _, Model as _};
use yamusic_core::audio::output::TAP;
use yamusic_core::audio::spectrum::{Bar, Spectrum, BARS};

use super::{App, SpectrumBar};

/// Столбиков в секунду: движение читается глазом, а окно перерисовывается вчетверо реже, чем при 60.
const FPS: u64 = 30;
/// Отвод молчит дольше — звука нет (выход закрыт или переоткрывается): столбики спадают.
const STALE: Duration = Duration::from_millis(150);

/// Включатель анализатора: интерфейс ставит, поток проверяет.
#[derive(Clone, Default)]
pub struct Switch(Arc<AtomicBool>);

impl Switch {
    /// Показано ли окно анализатора. Только тогда поток считает, а отвод пишет кольцо.
    pub fn set(&self, on: bool) {
        if self.0.swap(on, Ordering::Relaxed) != on {
            TAP.listen_spectrum(on);
        }
    }

    pub fn get(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Поток анализатора: читает кольцо отвода и раз в кадр отдаёт столбики через `set_bars`.
pub fn spawn(switch: Switch, set_bars: impl Fn([Bar; BARS]) + Send + 'static) {
    let wanted = Arc::clone(&switch.0);
    std::thread::Builder::new().name("spectrum".into()).spawn(move || run(wanted, set_bars)).expect("spectrum thread");
}

fn run(wanted: Arc<AtomicBool>, set_bars: impl Fn([Bar; BARS])) {
    let mut spectrum = Spectrum::default();
    let mut shown = [Bar::default(); BARS];
    let (mut writes, mut changed) = (0, None);
    let mut last = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(1000 / FPS));
        let now = Instant::now();
        let dt = now.duration_since(last).as_secs_f32();
        last = now;
        if !wanted.load(Ordering::Relaxed) {
            // Отвод без нас не пишется: первое окно после включения считается несвежим.
            writes = TAP.writes();
            changed = None;
            continue;
        }
        let w = TAP.writes();
        if w != writes {
            (writes, changed) = (w, Some(now));
        }
        let (window, rate) = TAP.window();
        let bars = match changed {
            Some(at) if now.duration_since(at) < STALE => spectrum.push(&window, rate, dt),
            _ => spectrum.idle(dt),
        };
        // Не изменившаяся картинка (тишина) перерисовки не стоит.
        if bars == shown {
            continue;
        }
        shown = bars;
        set_bars(bars);
    }
}

impl super::Ctx {
    /// Новые столбики от потока анализатора: в общую модель `App.spectrum`.
    pub(super) fn set_spectrum(&self, bars: &[Bar; BARS]) {
        for (i, bar) in bars.iter().enumerate() {
            self.spectrum_rows.set_row_data(i, SpectrumBar { level: bar.level, peak: bar.peak });
        }
    }

    /// Анализатор нужен, только когда показано окно ретро-плеера: в остальных видах
    /// мини-панели и в обычном окне поток спит, а отвод не пишет кольцо. Вызывается
    /// из sync_player (тик 4 Гц + уведомления движка) — одно место покрывает смену
    /// вида, свёрнутости и кожи.
    pub(super) fn sync_spectrum(&self) {
        let ui = self.ui();
        let app = ui.global::<App>();
        let on = app.get_mini()
            && !app.get_classic()
            && !app.get_mini_shaded()
            && app.get_mini_style().as_str() == "winamp";
        if on == self.spectrum.get() {
            return;
        }
        self.spectrum.set(on);
        if !on {
            // Ушедшее окно не должно вернуться со старой картинкой.
            for i in 0..BARS {
                self.spectrum_rows.set_row_data(i, SpectrumBar::default());
            }
        }
    }
}
