//! Loudness integrata (ITU-R BS.1770, semplificata) per normalizzare i suoni della soundboard.

use crate::biquad::{Coeffs, State};

/// Loudness integrata in LUFS di un audio stereo a 48 kHz. `None` se è tutto silenzio.
pub fn integrated_lufs(l: &[f32], r: &[f32]) -> Option<f32> {
    // Filtro K a 48 kHz (coefficienti dalla norma).
    let shelf = Coeffs::raw([1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85], [1.0, -1.690_659_293_182_41, 0.732_480_774_215_85]);
    let hp = Coeffs::raw([1.0, -2.0, 1.0], [1.0, -1.990_047_454_833_98, 0.990_072_250_366_21]);

    let n = l.len().min(r.len());
    const SUB: usize = 4_800; // blocchi da 100 ms, gating su finestre da 400 ms con sovrapposizione 75%
    let mut sub_power = Vec::with_capacity(n / SUB + 1);
    let mut st = [[State::default(); 2]; 2];
    let mut acc = 0.0f64;
    let mut count = 0usize;
    for i in 0..n {
        for (ch, x) in [l[i], r[i]].into_iter().enumerate() {
            let [s0, s1] = &mut st[ch];
            let y = s1.run(&hp, s0.run(&shelf, x));
            acc += (y as f64) * (y as f64);
        }
        count += 1;
        if count == SUB {
            sub_power.push(acc / SUB as f64);
            acc = 0.0;
            count = 0;
        }
    }
    if count > 0 {
        sub_power.push(acc / count as f64);
    }
    // Per i suoni brevissimi (meno di 400 ms) usiamo quello che c'è.
    let blocks: Vec<f64> = if sub_power.len() < 4 {
        vec![sub_power.iter().sum::<f64>() / sub_power.len().max(1) as f64]
    } else {
        sub_power.windows(4).map(|w| w.iter().sum::<f64>() / 4.0).collect()
    };
    let lufs = |p: f64| -0.691 + 10.0 * p.max(1e-12).log10();
    let abs_gated: Vec<f64> = blocks.into_iter().filter(|&p| lufs(p) > -70.0).collect();
    if abs_gated.is_empty() {
        return None;
    }
    let rel = lufs(abs_gated.iter().sum::<f64>() / abs_gated.len() as f64) - 10.0;
    let gated: Vec<f64> = abs_gated.into_iter().filter(|&p| lufs(p) > rel).collect();
    Some(lufs(gated.iter().sum::<f64>() / gated.len() as f64) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_tone() {
        // Un seno a 1 kHz da -20 dBFS su entrambi i canali misura circa -20 LUFS (+3 per i due canali).
        let amp = 10f32.powf(-20.0 / 20.0);
        let x: Vec<f32> = (0..48_000 * 3).map(|i| amp * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48_000.0).sin()).collect();
        let v = integrated_lufs(&x, &x).unwrap();
        assert!((v - (-20.0)).abs() < 0.7, "misurati {v} LUFS");
        assert!(integrated_lufs(&vec![0.0; 48_000], &vec![0.0; 48_000]).is_none());
    }
}
