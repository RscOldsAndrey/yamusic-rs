//! Спектр для анализатора: окно звука → БПФ → уровни столбцов со сглаживанием и пиками.

/// Размер окна БПФ: степень двойки; на 44,1 кГц это 23 мс — различимы низкие частоты.
pub const WINDOW: usize = 1024;
/// Сколько столбцов рисует анализатор.
pub const BARS: usize = 20;
/// Шкала столбцов — диапазон эквалайзера.
const LOW_HZ: f32 = 50.0;
const HIGH_HZ: f32 = 16_000.0;
/// Границы шкалы в децибелах: 0 дБ — синус во всю шкалу; ниже порога столбец пуст.
const TOP_DB: f32 = -18.0;
const FLOOR_DB: f32 = -78.0;
/// Спад столбца и пика, доли шкалы в секунду.
const FALL: f32 = 2.2;
const PEAK_FALL: f32 = 0.55;

/// Столбец анализатора и его пик, доли высоты.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bar {
    pub level: f32,
    pub peak: f32,
}

/// Границы частот столбца: [низ, верх). Шкала геометрическая: столбцы делят диапазон
/// на равные доли октавы, поэтому нижний столбец не съедает полшкалы.
pub fn bar_hz(bar: usize) -> (f32, f32) {
    let step = (HIGH_HZ / LOW_HZ).powf(1.0 / BARS as f32);
    let lo = LOW_HZ * step.powi(bar as i32);
    (lo, LOW_HZ * step.powi(bar as i32 + 1))
}

/// БПФ radix-2 с заранее посчитанными поворачивающими множителями и окном Ханна.
#[derive(Debug)]
pub struct Fft {
    n: usize,
    /// Перестановка индексов в порядке, обратном битам: с неё начинают бабочки.
    rev: Vec<usize>,
    /// Повороты e^{-2πi·k/n} для k < n/2.
    cos: Vec<f32>,
    sin: Vec<f32>,
    /// Окно Ханна: без него боковые лепестки одного тона светят соседние столбцы.
    window: Vec<f32>,
}

impl Fft {
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two(), "размер БПФ — степень двойки: {n}");
        let bits = n.trailing_zeros();
        let rev = (0..n).map(|i| i.reverse_bits() >> (usize::BITS - bits)).collect();
        let (cos, sin): (Vec<f32>, Vec<f32>) = (0..n / 2)
            .map(|k| {
                let a = -2.0 * std::f32::consts::PI * k as f32 / n as f32;
                (a.cos(), a.sin())
            })
            .unzip();
        let window = (0..n)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos())
            .collect();
        Self { n, rev, cos, sin, window }
    }

    /// Размер преобразования.
    pub fn size(&self) -> usize {
        self.n
    }

    /// Прямое преобразование на месте; длины массивов — по `len`.
    pub fn forward(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        for (i, &r) in self.rev.iter().enumerate() {
            if r > i {
                re.swap(i, r);
                im.swap(i, r);
            }
        }
        // Бабочки от пар соседних отсчётов до половины окна; шаг по таблице поворотов вдвое
        // меньше на каждом уровне.
        let (mut len, mut stride) = (2, n / 2);
        while len <= n {
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (c, s) = (self.cos[k * stride], self.sin[k * stride]);
                    let (a, b) = (start + k, start + k + len / 2);
                    // Произведение e^{-iθ}·X_b: s здесь уже синус отрицательного угла.
                    let (wr, wi) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    re[b] = re[a] - wr;
                    im[b] = im[a] - wi;
                    re[a] += wr;
                    im[a] += wi;
                }
            }
            len *= 2;
            stride /= 2;
        }
    }
}

/// Уровни столбцов 0..1 по окну (старые → новые), без сглаживания.
pub fn bands(fft: &Fft, samples: &[f32], rate: u32) -> [f32; BARS] {
    let n = fft.size();
    assert_eq!(n, WINDOW);
    // Последние n отсчётов; более короткое окно дополняется тишиной.
    let take = samples.len().min(n);
    let mut re = [0f32; WINDOW];
    for (dst, (s, w)) in re.iter_mut().zip(samples[samples.len() - take..].iter().zip(fft.window[n - take..].iter())) {
        *dst = s * w;
    }
    let mut im = [0f32; WINDOW];
    fft.forward(&mut re, &mut im);

    // Ширина бина; столбец берёт самый громкий из своих бинов — усреднение осаждало бы
    // верхние столбцы, где бинов в десятки раз больше.
    let hz = rate.max(8000) as f32 / n as f32;
    let mut out = [0f32; BARS];
    let mut lo = 1;
    for (bar, level) in out.iter_mut().enumerate() {
        // Выше частоты Найквиста бинов нет — столбец пуст.
        if lo >= n / 2 {
            break;
        }
        let (_, hi_hz) = bar_hz(bar);
        let hi = ((hi_hz / hz).round() as usize).saturating_sub(1).clamp(lo, n / 2 - 1);
        // 4/n: синус амплитуды A даёт в своём бине A·n/4 после окна Ханна.
        let peak = (lo..=hi).map(|k| 4.0 * re[k].hypot(im[k]) / n as f32).fold(0f32, f32::max);
        *level = if peak == 0.0 {
            0.0
        } else {
            ((20.0 * peak.log10() - FLOOR_DB) / (TOP_DB - FLOOR_DB)).clamp(0.0, 1.0)
        };
        lo = hi + 1;
    }
    out
}

#[derive(Debug)]
pub struct Spectrum {
    fft: Fft,
    bars: [Bar; BARS],
}

impl Default for Spectrum {
    fn default() -> Self {
        Self { fft: Fft::new(WINDOW), bars: [Bar::default(); BARS] }
    }
}

impl Spectrum {
    /// Новое окно звука; `dt` — сколько секунд прошло с прошлого окна.
    pub fn push(&mut self, samples: &[f32], rate: u32, dt: f32) -> [Bar; BARS] {
        let dt = dt.max(0.0);
        let levels = bands(&self.fft, samples, rate);
        for (bar, &level) in self.bars.iter_mut().zip(&levels) {
            bar.level = level.max(bar.level - FALL * dt);
            bar.peak = level.max(bar.peak - PEAK_FALL * dt).max(bar.level);
        }
        self.bars
    }

    /// Звука нет (пауза, выход переоткрывается): столбцы и пики спадают.
    pub fn idle(&mut self, dt: f32) -> [Bar; BARS] {
        let dt = dt.max(0.0);
        for bar in &mut self.bars {
            bar.level = (bar.level - FALL * dt).max(0.0);
            bar.peak = (bar.peak - PEAK_FALL * dt).max(bar.level);
        }
        self.bars
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Синус в геометрическом центре столбца.
    fn tone(bar: usize, amp: f32, rate: u32) -> Vec<f32> {
        let (lo, hi) = bar_hz(bar);
        let hz = (lo * hi).sqrt();
        (0..WINDOW).map(|i| amp * (2.0 * PI as f32 * hz * i as f32 / rate as f32).sin()).collect()
    }

    /// Бар, в котором лежит частота тона из `tone`.
    fn bar_of(hz: f32) -> usize {
        (0..BARS).find(|&b| { let (lo, hi) = bar_hz(b); lo <= hz && hz < hi }).expect("частота в шкале")
    }

    #[test]
    fn bar_edges_grow_geometrically_from_50_hz_to_16_khz() {
        assert_eq!(bar_hz(0).0, 50.0);
        assert!((bar_hz(BARS - 1).1 - 16_000.0).abs() < 1.0);
        let ratio = bar_hz(1).0 / bar_hz(0).0;
        for b in 0..BARS - 1 {
            let (lo, hi) = bar_hz(b);
            let (next, _) = bar_hz(b + 1);
            assert_eq!(hi, next, "столбцы вплотную");
            assert!((next / lo - ratio).abs() < 1e-3, "шаг шкалы одинаковый");
        }
    }

    #[test]
    fn fft_matches_naive_dft() {
        for n in [8usize, 64, 1024] {
            // Детерминированный шум: значения разные в каждом бине.
            let mut seed = 12345u32;
            let mut next = move || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
            };
            let re: Vec<f32> = (0..n).map(|_| next()).collect();
            let im: Vec<f32> = (0..n).map(|_| next()).collect();
            let (mut fre, mut fim) = (re.clone(), im.clone());
            Fft::new(n).forward(&mut fre, &mut fim);
            for k in 0..n {
                let (mut nr, mut ni) = (0f64, 0f64);
                for t in 0..n {
                    let a = -2.0 * PI * (k * t) as f64 / n as f64;
                    nr += re[t] as f64 * a.cos() - im[t] as f64 * a.sin();
                    ni += re[t] as f64 * a.sin() + im[t] as f64 * a.cos();
                }
                assert!((fre[k] as f64 - nr).abs() < 2e-3 * 64.0f64.sqrt() && (fim[k] as f64 - ni).abs() < 2e-3 * 64.0f64.sqrt(), "n={n} k={k}: {} {} против {nr} {ni}", fre[k], fim[k]);
            }
        }
    }

    #[test]
    fn tone_lights_its_own_bar() {
        for rate in [44_100u32, 48_000] {
            let fft = Fft::new(WINDOW);
            for bar in [2usize, 9, 17] {
                let (lo, hi) = bar_hz(bar);
                let hz = (lo * hi).sqrt();
                let levels = bands(&fft, &tone(bar, 0.5, rate), rate);
                assert!(levels[bar] > 0.9, "{rate} Гц, столбец {bar}: {}", levels[bar]);
                // Боковые лепестки окна Ханна у чистого тона: на 58 дБ ниже пика в 7–10 бинах
                // от него. На низких столбцах это соседние 8 столбцов, поэтому порог для
                // дальних — 0,12, а не ноль; в музыке широкополосный сигнал их маскирует.
                for (b, &level) in levels.iter().enumerate() {
                    if b.abs_diff(bar) >= 8 {
                        assert!(level < 0.12, "{rate} Гц, тон {hz:.0} Гц просачивается в столбец {b}: {level}");
                    }
                }
            }
        }
    }

    #[test]
    fn silence_is_empty() {
        let levels = bands(&Fft::new(WINDOW), &[0.0; WINDOW], 44_100);
        assert!(levels.iter().all(|&l| l == 0.0));
    }

    #[test]
    fn louder_tone_is_taller() {
        let fft = Fft::new(WINDOW);
        let bar = 9;
        let loud = bands(&fft, &tone(bar, 0.5, 44_100), 44_100)[bar];
        let quiet = bands(&fft, &tone(bar, 0.001, 44_100), 44_100)[bar];
        assert_eq!(loud, 1.0);
        assert!((0.2..0.4).contains(&quiet), "{quiet}");
    }

    #[test]
    fn bars_above_nyquist_stay_empty() {
        // Частота дискретизации ниже шкалы: верхние столбцы без своих бинов не рисуются.
        let fft = Fft::new(WINDOW);
        let levels = bands(&fft, &tone(0, 0.5, 8000), 8000);
        assert!(levels.iter().skip(15).all(|&l| l == 0.0), "{levels:?}");
    }

    #[test]
    fn bars_rise_at_once_and_fall_with_time() {
        let mut spectrum = Spectrum::default();
        let bar = 9;
        let raised = spectrum.push(&tone(bar, 0.5, 44_100), 44_100, 0.033);
        assert_eq!(raised[bar].level, 1.0);
        let fallen = spectrum.idle(0.1);
        assert!((fallen[bar].level - (1.0 - FALL * 0.1)).abs() < 1e-3, "{}", fallen[bar].level);
        let gone = spectrum.idle(10.0);
        assert_eq!(gone[bar].level, 0.0);
    }

    #[test]
    fn peaks_hold_above_bars_and_never_sink_below() {
        let mut spectrum = Spectrum::default();
        let bar = 9;
        spectrum.push(&tone(bar, 0.5, 44_100), 44_100, 0.033);
        let a = spectrum.idle(0.1);
        assert!((a[bar].peak - (1.0 - PEAK_FALL * 0.1)).abs() < 1e-3, "{}", a[bar].peak);
        let b = spectrum.idle(0.1);
        assert!((b[bar].peak - (1.0 - PEAK_FALL * 0.2)).abs() < 1e-3, "{}", b[bar].peak);
        for _ in 0..40 {
            let bars = spectrum.idle(0.1);
            assert!(bars.iter().all(|b| b.peak >= b.level && b.peak <= 1.0 && b.level >= 0.0));
        }
        assert_eq!(spectrum.idle(10.0)[bar].peak, 0.0);
    }

    #[test]
    fn bar_of_tone_helper_matches_the_tone() {
        // Страховка самих тестов: тон из `tone` действительно попадает в свой столбец.
        for bar in [0usize, 2, 9, 17, 19] {
            let (lo, hi) = bar_hz(bar);
            assert_eq!(bar_of((lo * hi).sqrt()), bar);
        }
    }
}
