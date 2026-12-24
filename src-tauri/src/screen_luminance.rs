//! 只返回弹幕窗客户区下方的粗略颜色分布，不复制、保存或发送原始截图。

#[derive(serde::Serialize)]
pub struct BackgroundGrid {
    columns: usize,
    rows: usize,
    // 逐行 RGB，左上角为原点。
    rgb: Vec<u8>,
}

#[cfg(any(target_os = "windows", test))]
fn downsample_bgra(
    pixels: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    cell: usize,
) -> Option<BackgroundGrid> {
    if width == 0
        || height == 0
        || stride < width.checked_mul(4)?
        || pixels.len() < stride.checked_mul(height)?
        || cell == 0
    {
        return None;
    }
    let columns = width.div_ceil(cell).min(64);
    let rows = height.div_ceil(cell).min(64);
    let mut rgb = Vec::with_capacity(columns * rows * 3);
    for row in 0..rows {
        for col in 0..columns {
            let mut sum = [0u64; 3];
            let mut count = 0;
            // 每格均匀取样，格子边界按比例划分，最后一格不因余数被拉伸。
            let xs = col * width / columns..(col + 1) * width / columns;
            let ys = row * height / rows..(row + 1) * height / rows;
            for y in ys.step_by(3) {
                for x in xs.clone().step_by(3) {
                    let i = y * stride + x * 4;
                    for c in 0..3 {
                        sum[c] += pixels[i + c] as u64;
                    }
                    count += 1;
                }
            }
            // Windows 放大镜回调的像素字节实测为 B、G、R、A。
            // 在每格求均值时一次性转成前端约定的 RGB，忽略透明度。
            let [blue, green, red] = sum;
            rgb.extend([red, green, blue].map(|v| ((v + count / 2) / count) as u8));
        }
    }
    Some(BackgroundGrid { columns, rows, rgb })
}

#[cfg(target_os = "windows")]
pub use native::sample;

#[cfg(target_os = "windows")]
mod native {
    use super::{downsample_bgra, BackgroundGrid};
    use std::{
        cell::Cell,
        sync::{mpsc, OnceLock},
        time::Duration,
    };
    use tokio::sync::oneshot;
    use windows::core::{w, GUID};
    use windows::Win32::{
        Foundation::{BOOL, HWND, POINT, RECT},
        Graphics::Gdi::{ClientToScreen, HRGN},
        UI::{HiDpi::GetDpiForWindow, Magnification::*, WindowsAndMessaging::*},
    };

    type Request = (isize, oneshot::Sender<Option<BackgroundGrid>>);

    // 放大镜控件有线程亲和性。串行复用一个隐藏宿主，空闲时释放原生资源。
    pub async fn sample(handle: isize) -> Option<BackgroundGrid> {
        static QUEUE: OnceLock<Option<mpsc::SyncSender<Request>>> = OnceLock::new();
        let queue = QUEUE
            .get_or_init(|| {
                let (tx, rx) = mpsc::sync_channel(2);
                std::thread::Builder::new()
                    .name("background-grid".into())
                    .spawn(move || worker(rx))
                    .ok()?;
                Some(tx)
            })
            .as_ref()?;
        let (tx, rx) = oneshot::channel();
        queue.try_send((handle, tx)).ok()?;
        rx.await.ok().flatten()
    }

    fn worker(rx: mpsc::Receiver<Request>) {
        while let Ok(mut request) = rx.recv() {
            let Some(mut sampler) = Sampler::new() else {
                let _ = request.1.send(None);
                continue;
            };
            loop {
                let (handle, reply) = request;
                if !reply.is_closed() {
                    let _ = reply.send(sampler.read(HWND(handle as _)));
                }
                let Ok(next) = rx.recv_timeout(Duration::from_secs(1)) else {
                    break;
                };
                request = next;
                // 给隐藏窗口处理显示器变化等消息。
                unsafe {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
    }

    // MagSetWindowSource 同步调用回调，数据仅在本次调用、当前线程内有效。
    thread_local! {
        static FRAME: Cell<Option<BackgroundGrid>> = const { Cell::new(None) };
        static CELL_SIZE: Cell<usize> = const { Cell::new(0) };
    }

    unsafe extern "system" fn on_frame(
        _: HWND,
        src: *mut std::ffi::c_void,
        header: MAGIMAGEHEADER,
        _: *mut std::ffi::c_void,
        _: MAGIMAGEHEADER,
        _: RECT,
        _: RECT,
        _: HRGN,
    ) -> BOOL {
        // 此 GUID 是回调声明的格式，实际字节顺序见 downsample_bgra。
        const MAG_SOURCE_FORMAT: GUID = GUID::from_u128(0xf5c7ad2d_6a8d_43dd_a7a8_a29935261ae9);
        let cell = CELL_SIZE.get();
        if cell == 0
            || src.is_null()
            || header.format != MAG_SOURCE_FORMAT
            || header.cbSize > isize::MAX as usize
        {
            return false.into();
        }
        let pixels = std::slice::from_raw_parts(src.cast::<u8>(), header.cbSize);
        let grid = pixels.get(header.offset as usize..).and_then(|bytes| {
            downsample_bgra(
                bytes,
                header.width as usize,
                header.height as usize,
                header.stride as usize,
                cell,
            )
        });
        FRAME.set(grid);
        true.into()
    }

    struct Sampler {
        host: HWND,
        control: HWND,
        size: (i32, i32),
    }

    impl Sampler {
        fn new() -> Option<Self> {
            unsafe {
                MagInitialize().ok().ok()?;
                let mut s = Self {
                    host: HWND::default(),
                    control: HWND::default(),
                    size: (0, 0),
                };
                s.host = CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    w!("STATIC"),
                    None,
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                )
                .ok()?;
                Some(s)
            }
        }

        fn read(&mut self, mut target: HWND) -> Option<BackgroundGrid> {
            unsafe {
                // 窗口关闭后，排队中的旧句柄可能已被其他进程复用。
                let mut owner = 0;
                GetWindowThreadProcessId(target, Some(&mut owner));
                if owner != std::process::id()
                    || !IsWindowVisible(target).as_bool()
                    || IsIconic(target).as_bool()
                {
                    return None;
                }
                let mut rect = RECT::default();
                let mut origin = POINT::default();
                GetClientRect(target, &mut rect).ok()?;
                ClientToScreen(target, &mut origin).ok().ok()?;
                let (width, height) = (rect.right, rect.bottom);
                if width < 1 || height < 1 {
                    return None;
                }
                if self.size != (width, height) {
                    // 实机上直接调整已采样控件的尺寸会触发原生异常。
                    // 按新尺寸创建子控件，成功后再替换旧控件；宿主和线程继续复用。
                    let control = CreateWindowExW(
                        WINDOW_EX_STYLE::default(),
                        WC_MAGNIFIER,
                        None,
                        WS_CHILD | WS_VISIBLE,
                        0,
                        0,
                        width,
                        height,
                        self.host,
                        None,
                        None,
                        None,
                    )
                    .ok()?;
                    if !MagSetImageScalingCallback(control, Some(on_frame)).as_bool() {
                        let _ = DestroyWindow(control);
                        return None;
                    }
                    if !self.control.is_invalid() {
                        let _ = DestroyWindow(self.control);
                    }
                    self.control = control;
                    self.size = (width, height);
                }
                // 仅从本次取色排除弹幕窗，不改变实际窗口可见性或其他应用的录屏行为。
                MagSetWindowFilterList(self.control, MW_FILTERMODE_EXCLUDE, 1, &mut target)
                    .ok()
                    .ok()?;
                let source = RECT {
                    left: origin.x,
                    top: origin.y,
                    right: origin.x + width,
                    bottom: origin.y + height,
                };
                FRAME.set(None);
                CELL_SIZE.set((GetDpiForWindow(target).max(96) as usize * 12) / 96);
                let ok = MagSetWindowSource(self.control, source);
                CELL_SIZE.set(0);
                ok.ok().ok()?;
                FRAME.take()
            }
        }
    }

    impl Drop for Sampler {
        fn drop(&mut self) {
            unsafe {
                if !self.host.is_invalid() {
                    let _ = DestroyWindow(self.host);
                }
                let _ = MagUninitialize();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_windows_screen_bytes_to_rgb_without_swapping_red_and_blue() {
        // Windows 实机色块：蓝色 #245CAC、纯蓝、纯红、纯绿、灰色。
        let pixels = [
            [172, 92, 36, 255],
            [255, 0, 0, 0],
            [0, 0, 255, 255],
            [0, 255, 0, 255],
            [140, 140, 140, 255],
        ];
        let grid = downsample_bgra(pixels.as_flattened(), 5, 1, 20, 1).unwrap();
        assert_eq!(
            grid.rgb,
            [36, 92, 172, 0, 0, 255, 255, 0, 0, 0, 255, 0, 140, 140, 140]
        );
    }

    #[test]
    fn keeps_interior_and_row_order_with_padded_stride() {
        let mut pixels = vec![0; 40 * 9];
        for y in 0..9 {
            for x in 0..9 {
                let i = 40 * y + 4 * x;
                let color = match (x / 3, y / 3) {
                    (1, 1) => [255, 255, 255],
                    (0, 0) => [20, 40, 80],
                    _ => [0, 0, 0],
                };
                pixels[i..i + 3].copy_from_slice(&color);
            }
        }
        let grid = downsample_bgra(&pixels, 9, 9, 40, 3).unwrap();
        assert_eq!((grid.columns, grid.rows), (3, 3));
        assert_eq!(&grid.rgb[..3], &[80, 40, 20]);
        assert_eq!(&grid.rgb[12..15], &[255; 3]);
        assert_eq!(&grid.rgb[24..], &[0; 3]);
    }

    #[test]
    fn averages_cells_and_rejects_incomplete_frames() {
        let mut pixels = vec![0; 4 * 8];
        pixels[12..15].copy_from_slice(&[200, 100, 50]);
        let grid = downsample_bgra(&pixels, 8, 1, 32, 4).unwrap();
        assert_eq!(grid.rgb, [25, 50, 100, 0, 0, 0]);
        assert!(downsample_bgra(&pixels, 8, 2, 32, 4).is_none());
        assert!(downsample_bgra(&pixels, 8, 1, 31, 4).is_none());
    }
}
