//! Ricampionamento con interpolazione Hermite.
//!
//! [`DriftResampler`] legge da un buffer riempito da un altro dispositivo
//! (con un suo clock e magari un'altra frequenza) e corregge piano piano la
//! velocità di lettura per tenere il buffer al livello voluto: così niente
//! click da buffer vuoto o pieno anche dopo ore.

/// Sorgente di frame stereo (tipicamente il lato consumer di un ring buffer).
pub trait FrameSource {
    fn available(&self) -> usize;
    fn pop(&mut self) -> Option<[f32; 2]>;
}

#[inline]
fn hermite(h: &[f32; 4], t: f32) -> f32 {
    let c0 = h[1];
    let c1 = 0.5 * (h[2] - h[0]);
    let c2 = h[0] - 2.5 * h[1] + 2.0 * h[2] - 0.5 * h[3];
    let c3 = 0.5 * (h[3] - h[0]) + 1.5 * (h[1] - h[2]);
    ((c3 * t + c2) * t + c1) * t + c0
}

pub struct DriftResampler {
    hist: [[f32; 4]; 2],
    frac: f64,
    base_ratio: f64,
    adjust: f64,
    target_fill: f64,
    avg_fill: f64,
    primed: bool,
    adaptive: bool,
    underruns: u64,
}

impl DriftResampler {
    /// `target_fill`: quanti frame (alla frequenza della sorgente) tenere in coda. Più alto = più latenza ma più sicuro.
    pub fn new(src_rate: u32, dst_rate: u32, target_fill: usize) -> Self {
        Self {
            hist: [[0.0; 4]; 2],
            frac: 0.0,
            base_ratio: src_rate as f64 / dst_rate as f64,
            adjust: 1.0,
            target_fill: target_fill.max(32) as f64,
            avg_fill: target_fill as f64,
            primed: false,
            adaptive: true,
            underruns: 0,
        }
    }

    /// Rapporto fisso, senza correzione della deriva: per quando chi riempie la coda è lo stesso thread che legge.
    pub fn fixed(src_rate: u32, dst_rate: u32) -> Self {
        Self { adaptive: false, primed: true, ..Self::new(src_rate, dst_rate, 32) }
    }

    pub fn underruns(&self) -> u64 {
        self.underruns
    }

    fn advance<S: FrameSource>(&mut self, src: &mut S) -> bool {
        match src.pop() {
            Some(f) => {
                for (h, x) in self.hist.iter_mut().zip(f) {
                    h.rotate_left(1);
                    h[3] = x;
                }
                true
            }
            None => false,
        }
    }

    /// Riempie `l` e `r` leggendo da `src`. Se la sorgente si svuota, completa con silenzio e riparte quando è di nuovo piena.
    pub fn process<S: FrameSource>(&mut self, src: &mut S, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if !self.adaptive {
            self.primed = true;
            self.render(src, &mut l[..n], &mut r[..n], self.base_ratio);
            return;
        }
        let fill = src.available() as f64;

        if !self.primed {
            if fill < self.target_fill {
                l[..n].fill(0.0);
                r[..n].fill(0.0);
                return;
            }
            self.primed = true;
            self.avg_fill = fill;
            self.adjust = 1.0;
        }

        // Troppa roba in coda (es. il thread si è bloccato): butta via l'eccesso per non accumulare ritardo.
        if fill > self.target_fill * 4.0 {
            let drop = (fill - self.target_fill) as usize;
            for _ in 0..drop {
                if !self.advance(src) {
                    break;
                }
            }
            self.avg_fill = self.target_fill;
        } else {
            self.avg_fill += (fill - self.avg_fill) * 0.05;
        }

        let err = (self.avg_fill - self.target_fill) / self.target_fill;
        let wanted = 1.0 + (err * 0.004).clamp(-0.005, 0.005);
        self.adjust += (wanted - self.adjust) * 0.1;
        let ratio = self.base_ratio * self.adjust;
        self.render(src, &mut l[..n], &mut r[..n], ratio);
    }

    fn render<S: FrameSource>(&mut self, src: &mut S, l: &mut [f32], r: &mut [f32], ratio: f64) {
        let n = l.len();
        for i in 0..n {
            let t = self.frac as f32;
            l[i] = hermite(&self.hist[0], t);
            r[i] = hermite(&self.hist[1], t);
            self.frac += ratio;
            while self.frac >= 1.0 {
                self.frac -= 1.0;
                if !self.advance(src) {
                    self.primed = false;
                    self.underruns += 1;
                    l[i + 1..n].fill(0.0);
                    r[i + 1..n].fill(0.0);
                    self.frac = 0.0;
                    return;
                }
            }
        }
    }
}

/// Ricampiona un intero buffer (per i file della soundboard).
pub fn resample_buffer(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if src_rate == dst_rate || input.is_empty() {
        return input.to_vec();
    }
    let ratio = src_rate as f64 / dst_rate as f64;
    let out_len = ((input.len() as f64) / ratio).floor() as usize;
    let at = |i: isize| -> f32 { input[i.clamp(0, input.len() as isize - 1) as usize] };
    // Su un ricampionamento verso il basso serve un minimo di filtro anti-aliasing: media mobile corta.
    (0..out_len)
        .map(|k| {
            let pos = k as f64 * ratio;
            let i = pos.floor() as isize;
            let t = (pos - i as f64) as f32;
            hermite(&[at(i - 1), at(i), at(i + 1), at(i + 2)], t)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct Q(VecDeque<[f32; 2]>);
    impl FrameSource for Q {
        fn available(&self) -> usize {
            self.0.len()
        }
        fn pop(&mut self) -> Option<[f32; 2]> {
            self.0.pop_front()
        }
    }

    #[test]
    fn keeps_fill_stable_with_clock_drift() {
        // La sorgente produce lo 0,3% più veloce del consumatore: il livello deve restare vicino al target.
        let mut q = Q(VecDeque::new());
        let mut rs = DriftResampler::new(48_000, 48_000, 480);
        let (mut l, mut r) = (vec![0.0; 480], vec![0.0; 480]);
        let mut produced = 0.0f64;
        let mut phase = 0.0f32;
        for block in 0..4000 {
            produced += 480.0 * 1.003;
            while produced >= 1.0 {
                produced -= 1.0;
                phase += 0.01;
                q.0.push_back([phase.sin(), phase.sin()]);
            }
            rs.process(&mut q, &mut l, &mut r);
            if block > 2000 {
                assert!(q.0.len() < 480 * 3, "coda cresciuta a {}", q.0.len());
            }
        }
        assert!(rs.underruns() <= 1);
    }

    #[test]
    fn fixed_ratio_consumes_exactly() {
        // 48 kHz -> 44,1 kHz: per 441 frame d'uscita servono ~480 frame d'ingresso.
        let mut q = Q((0..10_000).map(|i| [i as f32, i as f32]).collect());
        let mut rs = DriftResampler::fixed(48_000, 44_100);
        let (mut l, mut r) = (vec![0.0; 441], vec![0.0; 441]);
        for _ in 0..10 {
            rs.process(&mut q, &mut l, &mut r);
        }
        let used = 10_000 - q.0.len();
        assert!((used as i64 - 4_800).abs() <= 4, "consumati {used}");
        assert_eq!(rs.underruns(), 0);
    }

    #[test]
    fn converts_44k_to_48k() {
        let input: Vec<f32> = (0..44_100).map(|i| (i as f32 * 0.05).sin()).collect();
        let out = resample_buffer(&input, 44_100, 48_000);
        assert!((out.len() as i64 - 48_000).abs() <= 1);
    }
}
