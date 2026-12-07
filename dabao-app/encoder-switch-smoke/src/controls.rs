use bao1x_api::bio::{
    BioApi, BioCore, ClockMode, CoreConfig, CoreHandle, Fifo, IoConfig, IoConfigMode,
};
use bao1x_api::bio_resources::{BioResources, ResourceSpec};
use bao1x_api::iox::IoxHal;
use bao1x_api::{IoSetup, IoxDir, IoxEnable, IoxFunction, IoxPort, IoxValue};
use bao1x_hal::bio::{Bio, CoreCsr};
use utralib::utra::bio_bdma;

const ENCODER_A: (u8, u8) = (10, 26);
const ENCODER_B: (u8, u8) = (9, 25);
const BIO_SAMPLE_HZ: u32 = 20_000;
const DEBOUNCE_SAMPLES: u32 = 16;
const ENCODER_CODE: &[u8] = include_bytes!("../../../bio/quad_encoder/quad_encoder.bin");

const STOP_SWITCH: u8 = 8;

fn setup_pulled_up_input(iox: &IoxHal, pin: u8) {
    iox.setup_pin(
        IoxPort::PC,
        pin,
        Some(IoxDir::Input),
        Some(IoxFunction::Gpio),
        Some(IoxEnable::Enable),
        Some(IoxEnable::Enable),
        None,
        None,
    );
}

pub struct StopSwitch(IoxHal);

impl StopSwitch {
    pub fn new() -> Self {
        let iox = IoxHal::new();
        setup_pulled_up_input(&iox, STOP_SWITCH);
        Self(iox)
    }

    pub fn armed(&self) -> bool {
        self.0.get_gpio_pin_value(IoxPort::PC, STOP_SWITCH) == IoxValue::Low
    }
}

pub struct Encoder {
    fifo: CoreCsr,
    // Keep the FIFO0 mapping alive for as long as the CSR view is used.
    _fifo_handle: CoreHandle,
}

impl Encoder {
    pub fn new() -> Self {
        let (pin_a, bio_a) = ENCODER_A;
        let (pin_b, bio_b) = ENCODER_B;
        let mut bio = Bio::new();
        let spec = ResourceSpec::new("Signet quadrature encoder")
            .specific_core(BioCore::Core0)
            .fifo(Fifo::Fifo0)
            .pin(bio_a)
            .pin(bio_b);
        let grant = bio
            .claim_resources(&spec)
            .expect("encoder: BIO Core 0/FIFO0 unavailable");

        let iox = IoxHal::new();
        setup_pulled_up_input(&iox, pin_a);
        setup_pulled_up_input(&iox, pin_b);
        let mut code = [0; ENCODER_CODE.len().next_multiple_of(4)];
        code[..ENCODER_CODE.len()].copy_from_slice(ENCODER_CODE);
        let config = CoreConfig {
            clock_mode: ClockMode::TargetFreqInt(BIO_SAMPLE_HZ),
        };
        let actual_hz = bio
            .init_core(BioCore::Core0, (&code, None), config)
            .expect("encoder: could not initialize BIO Core 0");
        log::info!("encoder: BIO Core 0 sample frequency {actual_hz:?} Hz");

        // SAFETY: Encoder owns the handle for the entire lifetime of its CSR view.
        let fifo_handle = unsafe { bio.get_core_handle(Fifo::Fifo0) }
            .expect("encoder: FIFO0 mapping failed")
            .expect("encoder: FIFO0 already mapped");
        let mut fifo = CoreCsr::from_handle(&fifo_handle);

        bio.setup_io_config(IoConfig {
            mapped: (1 << bio_a) | (1 << bio_b),
            mode: IoConfigMode::SetOnly,
            ..IoConfig::default()
        })
        .expect("encoder: BIO pin mapping failed");
        bio.set_core_run_state(&grant, true);
        for word in [u32::from(bio_a), u32::from(bio_b), DEBOUNCE_SAMPLES] {
            fifo.csr.wo(bio_bdma::SFR_TXF0, word);
        }
        Self {
            fifo,
            _fifo_handle: fifo_handle,
        }
    }

    pub fn poll(&self) -> Option<i32> {
        (self.fifo.csr.rf(bio_bdma::SFR_FLEVEL_PCLK_REGFIFO_LEVEL0) > 0)
            .then(|| self.fifo.csr.r(bio_bdma::SFR_RXF0) as i32)
    }
}
