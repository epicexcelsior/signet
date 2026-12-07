use usb_bao1x::{UsbDeviceState, UsbHid};

pub fn usb_log(usb: &UsbHid, line: &str) {
    if usb.status() == UsbDeviceState::Configured {
        let bytes = line.as_bytes();
        let mut off = 0usize;
        let mut retries = 0usize;
        while off < bytes.len() && retries < 64 {
            match usb.serial_send(&bytes[off..]) {
                Ok(0) => {
                    retries += 1;
                    xous::yield_slice();
                }
                Ok(n) => {
                    off += n;
                    retries = 0;
                }
                Err(_) => break,
            }
        }
    }
}
