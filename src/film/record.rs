//! Films a window with Windows' own Graphics Capture: whatever draws it (a game's DirectX too), even behind another
//! window, with the yellow edge Windows puts around what is being filmed.

use super::{Film, Frame, LONGEST, Window};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::{Interface, Result, factory};
use windows_sys::Win32::Foundation::{HWND as Handle, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOTOWNER, GWL_EXSTYLE, GetAncestor, GetForegroundWindow, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindowAsync, WS_EX_TOOLWINDOW,
};

/// The least time between two pictures: 60 a second show what the eye sees, and leave a game its graphics card.
const EVERY: Duration = Duration::from_millis(16);

/// The windows that can be filmed, from the front one back: those Windows shows in the taskbar (a game in full screen is
/// minimised there once left), Pier's own aside.
pub fn windows() -> Vec<Window> {
    unsafe extern "system" fn see(hwnd: Handle, found: LPARAM) -> i32 {
        // SAFETY: `found` is the list `windows` lends for the time of the call.
        let found = unsafe { &mut *(found as *mut Vec<Window>) };
        if let Some(title) = title(hwnd) {
            found.push(Window { id: hwnd as isize, title });
        }
        1
    }
    let mut found: Vec<Window> = vec![];
    // SAFETY: `see` runs before the call returns, on this thread.
    unsafe { EnumWindows(Some(see), (&raw mut found) as LPARAM) };
    found
}

/// The title of a window the user can see and that is not Pier's.
fn title(hwnd: Handle) -> Option<String> {
    let mut text = [0u16; 200];
    let mut cloaked = 0u32;
    // SAFETY: plain Win32 questions on a window handle; a closed one answers with nothing.
    unsafe {
        let shown = IsWindowVisible(hwnd) != 0 && process(hwnd) != std::process::id();
        if !shown || GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
            return None;
        }
        // On another desktop, or an app Windows keeps asleep.
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
        let n = GetWindowTextW(hwnd, text.as_mut_ptr(), text.len() as i32);
        let title = String::from_utf16_lossy(&text[..n.max(0) as usize]).trim().to_owned();
        // The desktop itself.
        (cloaked == 0 && !title.is_empty() && title != "Program Manager").then_some(title)
    }
}

fn process(hwnd: Handle) -> u32 {
    let mut id = 0;
    // SAFETY: as above.
    unsafe { GetWindowThreadProcessId(hwnd, &raw mut id) };
    id
}

fn device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let on = |kind: D3D_DRIVER_TYPE| {
        let (mut device, mut context) = (None, None);
        // SAFETY: both outputs live through the call.
        unsafe {
            D3D11CreateDevice(
                None,
                kind,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&raw mut device),
                None,
                Some(&raw mut context),
            )?;
        }
        device.zip(context).ok_or_else(windows::core::Error::empty)
    };
    // Without a graphics card (a remote desktop), Windows draws on the processor.
    on(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| on(D3D_DRIVER_TYPE_WARP))
}

/// Films window `id`, brought to the front, until the user goes to another program, `stop`, or `LONGEST`.
pub fn record(id: isize, stop: &AtomicBool) -> Result<Film> {
    const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
    let hwnd = id as Handle;
    // SAFETY: this thread is the film's own; the window may close at any time, which every call bears.
    let item: GraphicsCaptureItem = unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        // What is filmed goes first.
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        if IsIconic(hwnd) != 0 {
            ShowWindowAsync(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
        factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(HWND(hwnd))?
    };
    let (device, context) = device()?;
    // SAFETY: `device` is alive.
    let shared: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)? }.cast()?;
    let mut size = item.Size()?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&shared, FORMAT, 3, size)?;
    let (arrived, frames) = channel();
    pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
        let _ = arrived.send(());
        Ok(())
    }))?;
    let session = pool.CreateCaptureSession(&item)?;
    // The pointer moves all the time: it would pass for what changes. Older Windows have neither setting.
    let _ = session.SetIsCursorCaptureEnabled(false);
    let _ = session.SetMinUpdateInterval(TimeSpan { Duration: EVERY.as_nanos() as i64 / 100 });
    session.StartCapture()?;

    let mut film = Film::default();
    let (mut first, mut was_in_front, mut last) = (None, false, None::<Instant>);
    let began = Instant::now();
    let owner = process(hwnd);
    let mut staging: Option<(ID3D11Texture2D, D3D11_TEXTURE2D_DESC)> = None;
    while !stop.load(Ordering::Relaxed) && began.elapsed().as_secs_f32() < LONGEST {
        let _ = frames.recv_timeout(Duration::from_millis(30));
        // An older Windows gives every picture there is.
        std::thread::sleep(last.map_or(Duration::ZERO, |last| EVERY.saturating_sub(last.elapsed())));
        // SAFETY: plain questions on window handles.
        let (there, front) = unsafe { (IsWindow(hwnd) != 0, GetForegroundWindow()) };
        // A dialog of the same program is still that program, and so is one another program shows for it.
        let in_front = process(front) == owner || unsafe { GetAncestor(front, GA_ROOTOWNER) } == hwnd;
        // Looked at before the picture is: once left, a window draws its title bar grey, which is not the problem. No
        // window at all is in front while Windows goes from one to the next: that is not leaving.
        if !there || was_in_front && !in_front && !front.is_null() {
            break;
        }
        was_in_front |= in_front;
        // The latest: those that came while the last one was being read are late already.
        let mut latest: Option<Direct3D11CaptureFrame> = None;
        while let Ok(frame) = pool.TryGetNextFrame() {
            if let Some(late) = latest.replace(frame) {
                let _ = late.Close();
            }
        }
        let Some(frame) = latest else { continue };
        last = Some(Instant::now());
        let mut take = || -> Result<()> {
            let at = frame.SystemRelativeTime()?.Duration;
            let at = (at - *first.get_or_insert(at)) as f32 / 1e7;
            let now = frame.ContentSize()?;
            // Larger than the pool's pictures, the window is cut: that one is not taken, the next one is whole.
            if now.Width <= size.Width
                && now.Height <= size.Height
                && let Some(picture) = read(&device, &context, &frame, &mut staging, at)?
            {
                film.add(picture);
            }
            frame.Close()?;
            if now != size && now.Width > 0 && now.Height > 0 {
                size = now;
                pool.Recreate(&shared, FORMAT, 3, size)?;
            }
            Ok(())
        };
        // The graphics card may restart in the middle, and that may be the very problem: what was filmed is kept.
        if let Err(e) = take() {
            if film.0.is_empty() {
                return Err(e);
            }
            break;
        }
    }
    let _ = session.Close();
    let _ = pool.Close();
    Ok(film)
}

/// The picture in `frame`, through `staging`, the texture the processor can read.
fn read(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    frame: &Direct3D11CaptureFrame,
    staging: &mut Option<(ID3D11Texture2D, D3D11_TEXTURE2D_DESC)>,
    at: f32,
) -> Result<Option<Frame>> {
    let content = frame.ContentSize()?;
    // SAFETY: the textures live through the calls; the mapped rows are read before they are given back, and no further
    // than the texture's own height and pitch.
    unsafe {
        let texture: ID3D11Texture2D = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
        let mut kind = D3D11_TEXTURE2D_DESC::default();
        texture.GetDesc(&raw mut kind);
        if staging.as_ref().is_none_or(|(_, k)| (k.Width, k.Height) != (kind.Width, kind.Height)) {
            let kind = D3D11_TEXTURE2D_DESC {
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                ..kind
            };
            let mut made = None;
            device.CreateTexture2D(&raw const kind, None, Some(&raw mut made))?;
            *staging = made.map(|t| (t, kind));
        }
        // A window made smaller fills only a corner of the texture it had.
        let (w, h) = (kind.Width.min(content.Width.max(0) as u32), kind.Height.min(content.Height.max(0) as u32));
        let Some((copy, _)) = staging.as_ref().filter(|_| w > 0 && h > 0) else { return Ok(None) };
        context.CopyResource(copy, &texture);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        context.Map(copy, 0, D3D11_MAP_READ, 0, Some(&raw mut map))?;
        let pitch = map.RowPitch as usize;
        let pixels = std::slice::from_raw_parts(map.pData.cast::<u8>(), pitch * h as usize);
        let picture = Frame::new(at, pixels, pitch, w, h);
        context.Unmap(copy, 0);
        Ok(Some(picture))
    }
}
