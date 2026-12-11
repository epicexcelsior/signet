#![no_std]
#![no_main]

mod framing;

use core::fmt::Write;
use embassy_executor::Spawner;
use embassy_futures::select::{select, Either};
#[cfg(feature = "uart-relay")]
use esp_hal::uart::{Config as UartConfig, DataBits, Parity, StopBits, Uart};
use esp_hal::{
    clock::CpuClock, interrupt::software::SoftwareInterruptControl, timer::timg::TimerGroup,
};
use esp_println::println;
use esp_radio::ble::controller::BleConnector;
#[cfg(not(feature = "uart-relay"))]
use framing::notification_chunks;
use framing::{FrameEvent, LineFramer};
use heapless::{String, Vec};
use trouble_host::att::{AttClient, AttReq};
use trouble_host::prelude::*;

const NAME: &str = "SIGNET-BLE";
// Keep identical to the `banner` characteristic attribute literal below.
const BANNER: &str = "UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6";
// trouble-host's 255-byte L2CAP pool subtracts its four-byte header: ATT_MTU=251.
const MAX_RX_WRITE_BYTES: usize = 248;

// UUID family: service ...0001; RX ...0002; TX ...0003; banner ...0004.
#[gatt_server]
struct Server {
    bridge: BridgeService,
}

#[gatt_service(uuid = "8e7f1a10-b2c3-4d5e-9f60-7369676e0001")]
struct BridgeService {
    #[characteristic(
        uuid = "8e7f1a10-b2c3-4d5e-9f60-7369676e0002",
        write,
        write_without_response
    )]
    rx: Vec<u8, MAX_RX_WRITE_BYTES>,
    #[characteristic(uuid = "8e7f1a10-b2c3-4d5e-9f60-7369676e0003", read, notify)]
    tx: Vec<u8, MAX_RX_WRITE_BYTES>,
    #[characteristic(
        uuid = "8e7f1a10-b2c3-4d5e-9f60-7369676e0004",
        read,
        value = "UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6"
    )]
    banner: &'static str,
}

esp_bootloader_esp_idf::esp_app_desc!();

#[panic_handler]
fn panic(info: &core::panic::PanicInfo<'_>) -> ! {
    println!("FATAL PANIC: {}", info);
    loop {
        core::hint::spin_loop();
    }
}

/// Fatal initialization/controller faults stay visible; do not hide them in retries.
async fn stopped() -> ! {
    core::future::pending().await
}

#[esp_rtos::main]
async fn main(_spawner: Spawner) {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    println!("SIGNET ESP32-C6 BLE BRIDGE | {}", BANNER);
    esp_alloc::heap_allocator!(size: 72 * 1024);
    let timer = TimerGroup::new(p.TIMG0);
    let interrupts = SoftwareInterruptControl::new(p.SW_INTERRUPT);
    esp_rtos::start(timer.timer0, interrupts.software_interrupt0);
    #[cfg(feature = "uart-relay")]
    println!("MODE UART RELAY | UART1 GPIO6 TX / GPIO7 RX | 115200 8N1 3.3V");
    #[cfg(not(feature = "uart-relay"))]
    println!("MODE DIAGNOSTIC LOOPBACK | no UART traffic");

    #[cfg(feature = "uart-relay")]
    let mut uart = match Uart::new(
        p.UART1,
        UartConfig::default()
            .with_baudrate(115_200)
            .with_data_bits(DataBits::_8)
            .with_parity(Parity::None)
            .with_stop_bits(StopBits::_1),
    ) {
        Ok(uart) => uart.with_tx(p.GPIO6).with_rx(p.GPIO7).into_async(),
        Err(error) => {
            println!("FATAL UART initialization: {:?}", error);
            stopped().await
        }
    };

    let connector = match BleConnector::new(p.BT, Default::default()) {
        Ok(connector) => connector,
        Err(error) => {
            println!("FATAL BLE initialization: {:?}", error);
            stopped().await
        }
    };
    let controller: ExternalController<_, 20> = ExternalController::new(connector);
    // Stable, device-specific static-random BLE address derived from the factory MAC.
    // HCI stores addresses least-significant octet first; top bits must be 11.
    let mac = esp_hal::efuse::base_mac_address();
    let mut address = [0u8; 6];
    for (dest, src) in address.iter_mut().zip(mac.as_bytes().iter().rev()) {
        *dest = *src;
    }
    address[5] |= 0xc0;
    let mut resources: HostResources<DefaultPacketPool, 1, 2> = HostResources::new();
    let stack =
        trouble_host::new(controller, &mut resources).set_random_address(Address::random(address));
    let Host {
        mut peripheral,
        mut runner,
        ..
    } = stack.build();
    let server = match Server::new_with_config(GapConfig::Peripheral(PeripheralConfig {
        name: NAME,
        appearance: &appearance::UNKNOWN,
    })) {
        Ok(server) => server,
        Err(error) => {
            println!("FATAL GATT configuration: {:?}", error);
            stopped().await
        }
    };
    println!("SIGNET-BLE GATT server ready | {}", BANNER);
    match select(
        runner.run(),
        peripheral_loop(
            &mut peripheral,
            &server,
            #[cfg(feature = "uart-relay")]
            &mut uart,
        ),
    )
    .await
    {
        Either::First(result) => println!("FATAL BLE controller stopped: {:?}", result),
        Either::Second(()) => println!("FATAL peripheral stopped"),
    }
    stopped().await
}

async fn peripheral_loop<'a, C: Controller>(
    peripheral: &mut Peripheral<'a, C, DefaultPacketPool>,
    server: &Server<'a>,
    #[cfg(feature = "uart-relay")] uart: &mut Uart<'_, esp_hal::Async>,
) {
    let mut advertisement = [0u8; 31];
    let len = match AdStructure::encode_slice(
        &[
            AdStructure::Flags(LE_GENERAL_DISCOVERABLE | BR_EDR_NOT_SUPPORTED),
            AdStructure::CompleteLocalName(NAME.as_bytes()),
        ],
        &mut advertisement,
    ) {
        Ok(len) => len,
        Err(error) => {
            println!("FATAL advertisement encoding: {:?}", error);
            return;
        }
    };
    // A separate scan response leaves ample room for the 128-bit service UUID.
    let service_uuid = [
        0x01, 0x00, 0x6e, 0x67, 0x69, 0x73, 0x60, 0x9f, 0x5e, 0x4d, 0xc3, 0xb2, 0x10, 0x1a, 0x7f,
        0x8e,
    ];
    let mut scan_data = [0u8; 31];
    let scan_len = match AdStructure::encode_slice(
        &[AdStructure::ServiceUuids128(&[service_uuid])],
        &mut scan_data,
    ) {
        Ok(len) => len,
        Err(error) => {
            println!("FATAL scan response encoding: {:?}", error);
            return;
        }
    };
    let mut seq = 0u64;
    loop {
        let advertiser = match peripheral
            .advertise(
                &Default::default(),
                Advertisement::ConnectableScannableUndirected {
                    adv_data: &advertisement[..len],
                    scan_data: &scan_data[..scan_len],
                },
            )
            .await
        {
            Ok(advertiser) => advertiser,
            Err(error) => {
                println!("FATAL advertising: {:?}", error);
                return;
            }
        };
        println!("SIGNET-BLE advertising; waiting for client");
        let connection = match advertiser.accept().await {
            Ok(connection) => connection,
            Err(error) => {
                println!("FATAL accept: {:?}", error);
                return;
            }
        };
        let connection = match connection.with_attribute_server(server) {
            Ok(connection) => connection,
            Err(error) => {
                println!("FATAL attribute connection: {:?}", error);
                return;
            }
        };
        println!("SIGNET-BLE connected");
        if let Err(error) = serve_connection(
            server,
            &connection,
            &mut seq,
            #[cfg(feature = "uart-relay")]
            uart,
        )
        .await
        {
            println!("Connection ended with GATT error: {:?}", error);
            if connection.raw().is_connected() {
                connection.raw().disconnect();
                while connection.raw().is_connected() {
                    if matches!(
                        connection.next().await,
                        GattConnectionEvent::Disconnected { .. }
                    ) {
                        break;
                    }
                }
            }
        }
        // Clear attribute values so no request/reply fragment crosses clients.
        let _ = server.set(&server.bridge.rx, &Vec::new());
        let _ = server.set(&server.bridge.tx, &Vec::new());
        #[cfg(feature = "uart-relay")]
        {
            // Discard hardware FIFO bytes as well as both line assemblers. A
            // delayed vault reply is still untrusted and must match a fresh ID.
            let mut discard = [0; 128];
            for _ in 0..32 {
                match uart.read_buffered(&mut discard) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) => {
                        println!("UART discard error: {:?}", error);
                        break;
                    }
                }
            }
        }
        // serve_connection owns and clears the framer; dropping this connection
        // releases its resources before immediately returning to advertising.
        println!("SIGNET-BLE disconnected; RX/TX cleared; restarting advertising");
    }
}

async fn serve_connection(
    server: &Server<'_>,
    connection: &GattConnection<'_, '_, DefaultPacketPool>,
    seq: &mut u64,
    #[cfg(feature = "uart-relay")] uart: &mut Uart<'_, esp_hal::Async>,
) -> Result<(), Error> {
    let mut framer = LineFramer::new();
    #[cfg(feature = "uart-relay")]
    let mut uart_framer = LineFramer::new();
    #[cfg(feature = "uart-relay")]
    let mut uart_bytes = [0; 128];
    loop {
        #[cfg(feature = "uart-relay")]
        let next = match select(connection.next(), uart.read_async(&mut uart_bytes)).await {
            Either::First(event) => event,
            Either::Second(result) => {
                let count = result.map_err(|error| {
                    println!("UART receive error: {:?}", error);
                    Error::InvalidValue
                })?;
                for byte in &uart_bytes[..count] {
                    if let Some(event) = uart_framer.push(*byte) {
                        if !matches!(event, FrameEvent::Object { .. }) {
                            println!("UART dropped malformed/oversized frame: {:?}", event);
                            return Err(Error::InvalidValue);
                        }
                        if let Some(bytes) = uart_framer.frame_bytes() {
                            notify_frame(server, connection, bytes).await?;
                        }
                    }
                }
                continue;
            }
        };
        #[cfg(not(feature = "uart-relay"))]
        let next = connection.next().await;
        match next {
            GattConnectionEvent::Disconnected { reason } => {
                framer.reset();
                #[cfg(feature = "uart-relay")]
                uart_framer.reset();
                println!("Disconnect reason: {:?}", reason);
                return Ok(());
            }
            GattConnectionEvent::Gatt { event } => {
                // Reject unsupported ATT Long Writes explicitly instead of silently dropping bytes.
                if matches!(
                    event.payload().incoming(),
                    AttClient::Request(AttReq::PrepareWrite { .. } | AttReq::ExecuteWrite { .. })
                ) {
                    event
                        .reject(AttErrorCode::REQUEST_NOT_SUPPORTED)?
                        .send()
                        .await;
                    continue;
                }
                // Copy this bounded ATT value so the write reply can be sent
                // before awaiting notifications (no write/notify deadlock).
                let mut incoming: Vec<u8, MAX_RX_WRITE_BYTES> = Vec::new();
                if let GattEvent::Write(ref write) = event {
                    if write.handle() == server.bridge.rx.handle {
                        if write.data().len() > MAX_RX_WRITE_BYTES {
                            event
                                .reject(AttErrorCode::INVALID_ATTRIBUTE_VALUE_LENGTH)?
                                .send()
                                .await;
                            continue;
                        }
                        incoming
                            .extend_from_slice(write.data())
                            .map_err(|_| Error::OutOfMemory)?;
                    }
                }
                event.accept()?.send().await;
                for byte in incoming {
                    if !connection.raw().is_connected() {
                        break;
                    }
                    if let Some(event) = framer.push(byte) {
                        #[cfg(feature = "uart-relay")]
                        if matches!(event, FrameEvent::Object { .. }) {
                            if let Some(mut bytes) = framer.frame_bytes() {
                                while !bytes.is_empty() {
                                    if !connection.raw().is_connected() {
                                        return Ok(());
                                    }
                                    let count = uart
                                        .write_async(&bytes[..bytes.len().min(64)])
                                        .await
                                        .map_err(|error| {
                                            println!("UART send error: {:?}", error);
                                            Error::InvalidValue
                                        })?;
                                    if count == 0 {
                                        return Err(Error::InvalidValue);
                                    }
                                    bytes = &bytes[count..];
                                }
                            }
                            continue;
                        }
                        let mut reply: String<384> = String::new();
                        match event {
                            FrameEvent::Object { rx_bytes, checksum } => {
                                *seq = seq.wrapping_add(1);
                                writeln!(reply, "{{\"bridge\":\"esp32c6-live\",\"status\":\"uart_pending_dabao_pc11_pb3\",\"zero_keys\":true,\"seq\":{},\"rx_bytes\":{},\"checksum\":{},\"note\":\"{}\"}}", seq, rx_bytes, checksum, BANNER).map_err(|_| Error::OutOfMemory)?;
                                println!("RX object seq={} rx_bytes={} checksum={}", seq, rx_bytes, checksum);
                            }
                            FrameEvent::Overflow => reply.push_str("{\"bridge\":\"esp32c6-live\",\"status\":\"error\",\"error\":\"frame_exceeds_4096_bytes\",\"zero_keys\":true}\n").map_err(|_| Error::OutOfMemory)?,
                            FrameEvent::InvalidObject => reply.push_str("{\"bridge\":\"esp32c6-live\",\"status\":\"error\",\"error\":\"invalid_utf8_object_framing\",\"zero_keys\":true}\n").map_err(|_| Error::OutOfMemory)?,
                        }
                        notify_frame(server, connection, reply.as_bytes()).await?;
                    }
                }
            }
            _ => {}
        }
    }
}

async fn notify_frame(
    server: &Server<'_>,
    connection: &GattConnection<'_, '_, DefaultPacketPool>,
    bytes: &[u8],
) -> Result<(), Error> {
    #[cfg(feature = "uart-relay")]
    let chunks = bytes.chunks(
        (connection.raw().att_mtu() as usize)
            .saturating_sub(3)
            .clamp(20, MAX_RX_WRITE_BYTES),
    );
    #[cfg(not(feature = "uart-relay"))]
    let chunks = notification_chunks(bytes);
    for chunk in chunks {
        if !connection.raw().is_connected() {
            break;
        }
        let value = Vec::from_slice(chunk).map_err(|_| Error::OutOfMemory)?;
        server.bridge.tx.notify(connection, &value).await?;
    }
    Ok(())
}
