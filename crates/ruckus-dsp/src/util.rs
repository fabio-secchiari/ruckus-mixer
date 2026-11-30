//! Conversioni e piccoli aiuti numerici.

/// Silenzio "pratico": sotto questa soglia consideriamo il segnale assente.
pub const SILENCE_DB: f32 = -100.0;

#[inline]
pub fn db_to_lin(db: f32) -> f32 {
    if db <= SILENCE_DB {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

#[inline]
pub fn lin_to_db(x: f32) -> f32 {
    if x <= 1e-5 {
        SILENCE_DB
    } else {
        20.0 * x.log10()
    }
}

/// Coefficiente di un filtro a un polo che raggiunge ~63% del target in `ms` millisecondi.
#[inline]
pub fn time_coeff(ms: f32, sample_rate: f32) -> f32 {
    if ms <= 0.0 {
        0.0
    } else {
        (-1.0 / (ms * 0.001 * sample_rate)).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_roundtrip() {
        for db in [-60.0f32, -12.0, -6.0, 0.0, 6.0] {
            assert!((lin_to_db(db_to_lin(db)) - db).abs() < 1e-3);
        }
        assert_eq!(db_to_lin(-120.0), 0.0);
        assert_eq!(lin_to_db(0.0), SILENCE_DB);
    }
}
