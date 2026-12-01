/// Two-sided 95% quantile of the normal distribution.
const NORMAL_95: f64 = 1.96;

/// The mean of independent samples and the half-width of its 95%
/// confidence interval, from the normal approximation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub mean: f64,
    /// `None` with fewer than two samples.
    pub margin_95: Option<f64>,
}

impl Estimate {
    pub fn of(samples: &[f64]) -> Estimate {
        let count = samples.len() as f64;
        if samples.is_empty() {
            return Estimate {
                mean: 0.0,
                margin_95: None,
            };
        }
        let mean = samples.iter().sum::<f64>() / count;
        if samples.len() < 2 {
            return Estimate {
                mean,
                margin_95: None,
            };
        }
        let variance = samples
            .iter()
            .map(|sample| (sample - mean).powi(2))
            .sum::<f64>()
            / (count - 1.0);
        let standard_error = (variance / count).sqrt();
        Estimate {
            mean,
            margin_95: Some(NORMAL_95 * standard_error),
        }
    }

    pub fn scaled(self, factor: f64) -> Estimate {
        Estimate {
            mean: self.mean * factor,
            margin_95: self.margin_95.map(|margin| margin * factor.abs()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_the_mean_and_the_margin() {
        let estimate = Estimate::of(&[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(estimate.mean, 2.5);
        let expected_margin = 1.96 * (1.666_666_666_666_666_7_f64 / 4.0).sqrt();
        assert!((estimate.margin_95.unwrap() - expected_margin).abs() < 1e-12);
    }

    #[test]
    fn has_no_margin_without_two_samples() {
        assert_eq!(Estimate::of(&[]).margin_95, None);
        assert_eq!(Estimate::of(&[3.0]).margin_95, None);
    }
}
