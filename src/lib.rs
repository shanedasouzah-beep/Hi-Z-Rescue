use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::num::NonZeroU32;
use std::sync::Arc;

mod dsp;
mod editor;
use dsp::ChannelDsp;

#[derive(Enum, PartialEq, Eq, Clone, Copy, Debug)]
pub enum InstrumentMode {
    #[name = "Guitar"]
    Guitar,
    #[name = "Bass"]
    Bass,
}

pub struct HiZRescue {
    params: Arc<HiZRescueParams>,
    sample_rate: f32,
    channels: [ChannelDsp; 2],
    last_mode: InstrumentMode,
    last_amount: f32,
    last_resonance: f32,
    last_tone_shift: f32,
    last_treble: f32,
    last_de_hiss: f32,
}

#[derive(Params)]
pub struct HiZRescueParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<EguiState>,

    #[id = "mode"]
    pub mode: EnumParam<InstrumentMode>,

    /// Overall low-Z impedance compensation intensity (scales curve + makeup gain).
    #[id = "amount"]
    pub amount: FloatParam,

    /// Boosts the damped passive pickup resonant peak.
    #[id = "resonance"]
    pub resonance: FloatParam,

    /// Shifts the pickup resonance center frequency (-50% to +50%).
    #[id = "tone_shift"]
    pub tone_shift: FloatParam,

    /// Restores rolled-off high frequencies via a high shelf.
    #[id = "treble"]
    pub treble: FloatParam,

    /// Synthesizes upper harmonics to restore pick attack and string clarity.
    #[id = "exciter"]
    pub exciter: FloatParam,

    /// Tames preamp/ADC hiss brought up by high-frequency compensation.
    #[id = "de_hiss"]
    pub de_hiss: FloatParam,

    /// Final output level trim.
    #[id = "output_gain"]
    pub output_gain: FloatParam,
}

impl Default for HiZRescue {
    fn default() -> Self {
        Self {
            params: Arc::new(HiZRescueParams::default()),
            sample_rate: 44100.0,
            channels: [ChannelDsp::default(); 2],
            last_mode: InstrumentMode::Guitar,
            last_amount: -1.0,
            last_resonance: -1.0,
            last_tone_shift: -999.0,
            last_treble: -1.0,
            last_de_hiss: -1.0,
        }
    }
}

impl Default for HiZRescueParams {
    fn default() -> Self {
        Self {
            editor_state: editor::default_state(),
            mode: EnumParam::new("Instrument", InstrumentMode::Guitar),
            amount: FloatParam::new(
                "Load Comp",
                0.75,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit("%")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            resonance: FloatParam::new(
                "Pickup Peak",
                0.65,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit("%")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            tone_shift: FloatParam::new(
                "Peak Shift",
                0.0,
                FloatRange::Linear { min: -0.5, max: 0.5 },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit("%")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            treble: FloatParam::new(
                "Treble / Air",
                0.65,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit("%")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            exciter: FloatParam::new(
                "Harmonic Exciter",
                0.35,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit("%")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            de_hiss: FloatParam::new(
                "De-Hiss",
                0.30,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_unit("%")
            .with_value_to_string(formatters::v2s_f32_percentage(0))
            .with_string_to_value(formatters::s2v_f32_percentage()),

            output_gain: FloatParam::new(
                "Output Gain",
                util::db_to_gain(0.0),
                FloatRange::Skewed {
                    min: util::db_to_gain(-18.0),
                    max: util::db_to_gain(18.0),
                    factor: FloatRange::gain_skew_factor(-18.0, 18.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(20.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(2))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),
        }
    }
}

/// Configures all biquad filters for one channel and returns the active resonance peak frequency (Hz).
pub(crate) fn configure_channel_filters(
    ch: &mut ChannelDsp,
    sr: f32,
    mode: InstrumentMode,
    amount: f32,
    resonance: f32,
    tone_shift: f32,
    treble: f32,
    de_hiss: f32,
) -> f32 {
    let shift_mult = 1.0 + tone_shift * 0.7;

    match mode {
        InstrumentMode::Guitar => {
            // Clean sub-rumble below guitar fundamental (~82 Hz)
            ch.input_hpf.set_high_pass(sr, 65.0, 0.707);
            // Subtle low-mid body compensation
            ch.body_shelf.set_low_shelf(sr, 180.0, 0.7, 1.5 * amount);
            // Passive guitar pickup resonant peak (base ~3.2 kHz, shifts ~2.1–4.3 kHz)
            let res_freq = 3200.0 * shift_mult;
            let res_db = 9.5 * resonance * (0.35 + 0.65 * amount);
            ch.resonance_bell.set_peaking(sr, res_freq, 1.75, res_db);
            // High-shelf air/sparkle to counter cable + low-Z roll-off
            let treble_db = 11.0 * treble * (0.35 + 0.65 * amount);
            ch.treble_shelf.set_high_shelf(sr, 4500.0, 0.65, treble_db);
            // Exciter sidechain band
            ch.exciter_hpf.set_high_pass(sr, 1800.0, 0.707);
            ch.exciter_lpf.set_low_pass(sr, 9500.0, 0.707);
            // Ultra-high hiss tame (16 kHz -> 7.5 kHz)
            let hiss_freq = 16000.0 - de_hiss * 8500.0;
            ch.hiss_lpf.set_low_pass(sr, hiss_freq, 0.707);
            res_freq
        }
        InstrumentMode::Bass => {
            // Keep sub-bass fundamental intact (~30-41 Hz), clean only subsonic DC/rumble
            ch.input_hpf.set_high_pass(sr, 28.0, 0.707);
            // Restore low-end weight lost to low-Z voltage divider
            ch.body_shelf.set_low_shelf(sr, 95.0, 0.7, 3.0 * amount);
            // Passive bass pickup resonant peak (base ~1.25 kHz, shifts ~810 Hz–1.69 kHz)
            let res_freq = 1250.0 * shift_mult;
            let res_db = 8.5 * resonance * (0.35 + 0.65 * amount);
            ch.resonance_bell.set_peaking(sr, res_freq, 1.45, res_db);
            // Presence / fret clank high-shelf
            let treble_db = 9.5 * treble * (0.35 + 0.65 * amount);
            ch.treble_shelf.set_high_shelf(sr, 2600.0, 0.65, treble_db);
            // Exciter sidechain band tuned for bass upper harmonics
            ch.exciter_hpf.set_high_pass(sr, 900.0, 0.707);
            ch.exciter_lpf.set_low_pass(sr, 6500.0, 0.707);
            // Hiss tame (13 kHz -> 5.0 kHz)
            let hiss_freq = 13000.0 - de_hiss * 8000.0;
            ch.hiss_lpf.set_low_pass(sr, hiss_freq, 0.707);
            res_freq
        }
    }
}

impl HiZRescue {
    fn update_filters(
        &mut self,
        mode: InstrumentMode,
        amount: f32,
        resonance: f32,
        tone_shift: f32,
        treble: f32,
        de_hiss: f32,
    ) {
        let sr = self.sample_rate;
        for ch in &mut self.channels {
            configure_channel_filters(ch, sr, mode, amount, resonance, tone_shift, treble, de_hiss);
        }

        self.last_mode = mode;
        self.last_amount = amount;
        self.last_resonance = resonance;
        self.last_tone_shift = tone_shift;
        self.last_treble = treble;
        self.last_de_hiss = de_hiss;
    }
}

impl Plugin for HiZRescue {
    const NAME: &'static str = "Hi-Z Rescue";
    const VENDOR: &'static str = "Hi-Z Rescue";
    const URL: &'static str = "https://github.com/robbert-vdh/nih-plug";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone())
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.reset();
        true
    }

    fn reset(&mut self) {
        for ch in &mut self.channels {
            ch.reset();
        }
        // Force filter recalculation on next process call
        self.last_amount = -1.0;
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let env_attack = (-1.0 / (0.005 * self.sample_rate)).exp();
        let env_release = (-1.0 / (0.080 * self.sample_rate)).exp();
        let gate_smooth = (-1.0 / (0.015 * self.sample_rate)).exp();

        for mut channel_samples in buffer.iter_samples() {
            let mode = self.params.mode.value();
            let amount = self.params.amount.smoothed.next();
            let resonance = self.params.resonance.smoothed.next();
            let tone_shift = self.params.tone_shift.smoothed.next();
            let treble = self.params.treble.smoothed.next();
            let exciter = self.params.exciter.smoothed.next();
            let de_hiss = self.params.de_hiss.smoothed.next();
            let out_gain = self.params.output_gain.smoothed.next();

            if mode != self.last_mode
                || (amount - self.last_amount).abs() > 1e-4
                || (resonance - self.last_resonance).abs() > 1e-4
                || (tone_shift - self.last_tone_shift).abs() > 1e-4
                || (treble - self.last_treble).abs() > 1e-4
                || (de_hiss - self.last_de_hiss).abs() > 1e-4
            {
                self.update_filters(mode, amount, resonance, tone_shift, treble, de_hiss);
            }

            // Gentle makeup gain for voltage-divider drop (+0 to +4.5 dB)
            let makeup_gain = 1.0 + amount * 0.68;

            for (ch_idx, sample) in channel_samples.iter_mut().enumerate() {
                if ch_idx >= self.channels.len() {
                    break;
                }
                let ch = &mut self.channels[ch_idx];
                let dry = *sample;

                // Envelope follower on dry signal for De-Hiss gate
                let abs_in = dry.abs();
                if abs_in > ch.env_follower {
                    ch.env_follower = env_attack * ch.env_follower + (1.0 - env_attack) * abs_in;
                } else {
                    ch.env_follower = env_release * ch.env_follower + (1.0 - env_release) * abs_in;
                }

                // Soft downward expander when De-Hiss > 0 and signal is near noise floor
                let threshold = 0.0004 + de_hiss * 0.004;
                let target_gate = if de_hiss > 0.01 && ch.env_follower < threshold {
                    let ratio = (ch.env_follower / threshold).clamp(0.0, 1.0);
                    1.0 - de_hiss * 0.75 * (1.0 - ratio * ratio)
                } else {
                    1.0
                };
                ch.gate_gain = gate_smooth * ch.gate_gain + (1.0 - gate_smooth) * target_gate;

                // Core EQ compensation chain
                let mut y = dry * makeup_gain;
                y = ch.input_hpf.process(y);
                y = ch.body_shelf.process(y);
                y = ch.resonance_bell.process(y);
                y = ch.treble_shelf.process(y);

                // Harmonic exciter: saturate band-limited upper mids/highs and blend
                if exciter > 0.001 {
                    let ex_band = ch.exciter_lpf.process(ch.exciter_hpf.process(dry * makeup_gain));
                    // Asymmetric soft-clip adds both odd and even upper harmonics
                    let driven = ex_band * (1.5 + exciter * 4.5);
                    let saturated = (driven + 0.12 * driven * driven).tanh() - (0.12 * ex_band * ex_band).tanh();
                    let harmonics = saturated - ex_band * 0.5;
                    y += harmonics * exciter * 0.55;
                }

                // De-hiss low-pass + dynamic gate + output gain
                y = ch.hiss_lpf.process(y);
                y *= ch.gate_gain * out_gain;

                *sample = y;
            }
        }

        ProcessStatus::Normal
    }
}

impl Vst3Plugin for HiZRescue {
    const VST3_CLASS_ID: [u8; 16] = *b"HiZRescuePlg0001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

nih_export_vst3!(HiZRescue);
