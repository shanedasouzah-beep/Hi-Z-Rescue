use std::f32::consts::PI;

/// Standard Direct Form II Transposed biquad filter.
#[derive(Clone, Copy, Debug, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    /// Magnitude response in dB at `freq` Hz for `sample_rate` Hz.
    pub fn magnitude_db(&self, freq: f32, sample_rate: f32) -> f32 {
        let w = 2.0 * PI * freq / sample_rate;
        let cos_w = w.cos();
        let sin_w = w.sin();
        let cos_2w = (2.0 * w).cos();
        let sin_2w = (2.0 * w).sin();

        let num_re = self.b0 + self.b1 * cos_w + self.b2 * cos_2w;
        let num_im = -self.b1 * sin_w - self.b2 * sin_2w;
        let den_re = 1.0 + self.a1 * cos_w + self.a2 * cos_2w;
        let den_im = -self.a1 * sin_w - self.a2 * sin_2w;

        let num_sq = num_re * num_re + num_im * num_im;
        let den_sq = (den_re * den_re + den_im * den_im).max(1e-20);
        10.0 * (num_sq / den_sq).max(1e-12).log10()
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        // Flush denormals to zero
        if self.z1.abs() < 1e-20 {
            self.z1 = 0.0;
        }
        if self.z2.abs() < 1e-20 {
            self.z2 = 0.0;
        }
        y
    }

    pub fn set_high_pass(&mut self, sample_rate: f32, freq: f32, q: f32) {
        let freq = freq.clamp(10.0, sample_rate * 0.45);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));

        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;

        self.b0 = ((1.0 + cos_w0) * 0.5) * inv_a0;
        self.b1 = -(1.0 + cos_w0) * inv_a0;
        self.b2 = ((1.0 + cos_w0) * 0.5) * inv_a0;
        self.a1 = (-2.0 * cos_w0) * inv_a0;
        self.a2 = (1.0 - alpha) * inv_a0;
    }

    pub fn set_low_pass(&mut self, sample_rate: f32, freq: f32, q: f32) {
        let freq = freq.clamp(20.0, sample_rate * 0.45);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));

        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;

        self.b0 = ((1.0 - cos_w0) * 0.5) * inv_a0;
        self.b1 = (1.0 - cos_w0) * inv_a0;
        self.b2 = ((1.0 - cos_w0) * 0.5) * inv_a0;
        self.a1 = (-2.0 * cos_w0) * inv_a0;
        self.a2 = (1.0 - alpha) * inv_a0;
    }

    pub fn set_peaking(&mut self, sample_rate: f32, freq: f32, q: f32, db_gain: f32) {
        let freq = freq.clamp(20.0, sample_rate * 0.45);
        let a = 10.0_f32.powf(db_gain / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));

        let a0 = 1.0 + alpha / a;
        let inv_a0 = 1.0 / a0;

        self.b0 = (1.0 + alpha * a) * inv_a0;
        self.b1 = (-2.0 * cos_w0) * inv_a0;
        self.b2 = (1.0 - alpha * a) * inv_a0;
        self.a1 = (-2.0 * cos_w0) * inv_a0;
        self.a2 = (1.0 - alpha / a) * inv_a0;
    }

    pub fn set_high_shelf(&mut self, sample_rate: f32, freq: f32, slope: f32, db_gain: f32) {
        let freq = freq.clamp(20.0, sample_rate * 0.45);
        let a = 10.0_f32.powf(db_gain / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let sqrt_a = a.sqrt();
        let alpha = (sin_w0 / 2.0) * ((a + 1.0 / a) * (1.0 / slope.max(0.1) - 1.0) + 2.0).max(0.01).sqrt();

        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + 2.0 * sqrt_a * alpha;
        let inv_a0 = 1.0 / a0;

        self.b0 = (a * ((a + 1.0) + (a - 1.0) * cos_w0 + 2.0 * sqrt_a * alpha)) * inv_a0;
        self.b1 = (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0)) * inv_a0;
        self.b2 = (a * ((a + 1.0) + (a - 1.0) * cos_w0 - 2.0 * sqrt_a * alpha)) * inv_a0;
        self.a1 = (2.0 * ((a - 1.0) - (a + 1.0) * cos_w0)) * inv_a0;
        self.a2 = ((a + 1.0) - (a - 1.0) * cos_w0 - 2.0 * sqrt_a * alpha) * inv_a0;
    }

    pub fn set_low_shelf(&mut self, sample_rate: f32, freq: f32, slope: f32, db_gain: f32) {
        let freq = freq.clamp(20.0, sample_rate * 0.45);
        let a = 10.0_f32.powf(db_gain / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let sqrt_a = a.sqrt();
        let alpha = (sin_w0 / 2.0) * ((a + 1.0 / a) * (1.0 / slope.max(0.1) - 1.0) + 2.0).max(0.01).sqrt();

        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + 2.0 * sqrt_a * alpha;
        let inv_a0 = 1.0 / a0;

        self.b0 = (a * ((a + 1.0) - (a - 1.0) * cos_w0 + 2.0 * sqrt_a * alpha)) * inv_a0;
        self.b1 = (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0)) * inv_a0;
        self.b2 = (a * ((a + 1.0) - (a - 1.0) * cos_w0 - 2.0 * sqrt_a * alpha)) * inv_a0;
        self.a1 = (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w0)) * inv_a0;
        self.a2 = ((a + 1.0) + (a - 1.0) * cos_w0 - 2.0 * sqrt_a * alpha) * inv_a0;
    }
}

/// Per-channel DSP state for Hi-Z Rescue.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChannelDsp {
    pub input_hpf: Biquad,
    pub body_shelf: Biquad,
    pub resonance_bell: Biquad,
    pub treble_shelf: Biquad,
    pub exciter_hpf: Biquad,
    pub exciter_lpf: Biquad,
    pub hiss_lpf: Biquad,
    pub env_follower: f32,
    pub gate_gain: f32,
}

impl ChannelDsp {
    pub fn reset(&mut self) {
        self.input_hpf.reset();
        self.body_shelf.reset();
        self.resonance_bell.reset();
        self.treble_shelf.reset();
        self.exciter_hpf.reset();
        self.exciter_lpf.reset();
        self.hiss_lpf.reset();
        self.env_follower = 0.0;
        self.gate_gain = 1.0;
    }
}
