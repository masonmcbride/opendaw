// Win32 input, GDI output and waveOut. All gestures and audio generation live in the shared editor.
use super::*;
use core::ffi::{c_char, c_void};
use core::ptr::null_mut;
use core::sync::atomic::AtomicBool;
type H = isize;
type Ptr = *mut c_void;
type Text = *const c_char;

#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Rect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}
#[repr(C)]
struct Class {
    style: u32,
    proc: extern "system" fn(H, u32, usize, isize) -> isize,
    extra: i32,
    win_extra: i32,
    instance: H,
    icon: H,
    cursor: H,
    bg: H,
    menu: Text,
    name: Text,
}
#[repr(C)]
struct Msg {
    hwnd: H,
    id: u32,
    w: usize,
    l: isize,
    time: u32,
    x: i32,
    y: i32,
    private: u32,
}

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn ExitProcess(code: u32) -> !;
    fn GetModuleHandleA(name: Text) -> H;
    fn CloseHandle(h: H) -> i32;
    fn CreateFileW(
        name: *const u16,
        mode: u32,
        share: u32,
        security: Ptr,
        create: u32,
        flags: u32,
        t: H,
    ) -> H;
    fn ReadFile(h: H, buf: Ptr, len: u32, n: &mut u32, o: Ptr) -> i32;
    fn WriteFile(h: H, buf: *const u8, len: u32, n: &mut u32, o: Ptr) -> i32;
    fn MoveFileExW(old: *const u16, new: *const u16, flags: u32) -> i32;
    fn DeleteFileW(name: *const u16) -> i32;
}
#[link(name = "dwmapi", kind = "raw-dylib")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: H, attribute: u32, value: &u32, size: u32) -> i32;
}
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn ShowWindow(hwnd: H, command: i32) -> i32;
    fn RegisterClassA(info: &Class) -> u16;
    fn CreateWindowExA(
        ex: u32,
        class: Text,
        title: Text,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        menu: H,
        inst: H,
        param: Ptr,
    ) -> H;
    fn LoadCursorA(inst: H, name: Text) -> H;
    fn DefWindowProcA(hwnd: H, msg: u32, w: usize, l: isize) -> isize;
    fn PeekMessageA(msg: &mut Msg, hwnd: H, min: u32, max: u32, remove: u32) -> i32;
    fn DispatchMessageA(msg: &Msg) -> isize;
    fn MsgWaitForMultipleObjectsEx(n: u32, handles: Ptr, ms: u32, mask: u32, flags: u32) -> u32;
    fn GetKeyState(key: i32) -> i16;
    fn GetClientRect(hwnd: H, r: &mut Rect) -> i32;
    fn GetDC(hwnd: H) -> H;
    fn ReleaseDC(hwnd: H, dc: H) -> i32;
    fn SetCapture(hwnd: H) -> H;
    fn ReleaseCapture() -> i32;
    fn SetProcessDPIAware() -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn SetWindowTextW(hwnd: H, text: *const u16) -> i32;
    fn MessageBoxA(hwnd: H, text: Text, title: Text, flags: u32) -> i32;
    fn FillRect(dc: H, r: &Rect, brush: H) -> i32;
}
#[link(name = "gdi32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: H) -> H;
    fn CreateCompatibleBitmap(dc: H, w: i32, h: i32) -> H;
    fn DeleteDC(dc: H) -> i32;
    fn SelectObject(dc: H, obj: H) -> H;
    fn DeleteObject(obj: H) -> i32;
    fn GetStockObject(i: i32) -> H;
    fn SetDCBrushColor(dc: H, rgb: u32) -> u32;
    fn SetTextColor(dc: H, rgb: u32) -> u32;
    fn SetBkMode(dc: H, mode: i32) -> i32;
    fn CreateFontA(
        h: i32,
        w: i32,
        a: i32,
        b: i32,
        weight: i32,
        i: u32,
        u: u32,
        s: u32,
        cs: u32,
        out: u32,
        clip: u32,
        q: u32,
        pitch: u32,
        name: Text,
    ) -> H;
    fn TextOutW(dc: H, x: i32, y: i32, txt: *const u16, n: i32) -> i32;
    fn TextOutA(dc: H, x: i32, y: i32, txt: Text, n: i32) -> i32;
    fn BitBlt(dc: H, x: i32, y: i32, w: i32, h: i32, src: H, sx: i32, sy: i32, op: u32) -> i32;
    fn StretchDIBits(
        dc: H,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
        pixels: *const u32,
        info: *const i32,
        usage: u32,
        op: u32,
    ) -> i32;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}
static CLOSE: AtomicBool = AtomicBool::new(false);
static REDRAW: AtomicBool = AtomicBool::new(true);
extern "system" fn proc(hwnd: H, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        0x10 => {
            CLOSE.store(true, Relaxed);
            return 0;
        }
        0x0f | 5 => REDRAW.store(true, Relaxed),
        0x14 => return 1,
        _ => {}
    }
    unsafe { DefWindowProcA(hwnd, msg, w, l) }
}

fn bgr(c: u32) -> u32 {
    (c & 255) << 16 | (c & 0xff00) | c >> 16
}
struct Gdi {
    dc: H,
    width: i32,
    height: i32,
    fonts: [H; 4],
}
impl Gdi {
    fn x(&self, n: i32) -> i32 {
        n * self.width / W
    }
    fn y(&self, n: i32) -> i32 {
        n * self.height / HGT
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        // Keep one-pixel grid lines visible when the window is scaled down.
        let (l, t) = (self.x(x), self.y(y));
        let r = Rect { l, t, r: self.x(x + w).max(l + 1), b: self.y(y + h).max(t + 1) };
        unsafe {
            SetDCBrushColor(self.dc, bgr(c));
            FillRect(self.dc, &r, GetStockObject(18));
        }
    }
    fn text(&self, x: i32, y: i32, text: &str, size: usize, c: u32) {
        unsafe {
            SelectObject(self.dc, self.fonts[size]);
            SetTextColor(self.dc, bgr(c));
            if text.is_ascii() {
                TextOutA(self.dc, self.x(x), self.y(y), text.as_ptr().cast(), text.len() as i32);
            } else {
                let chars = wide::<128>(text);
                let n = chars.iter().position(|&c| c == 0).unwrap();
                TextOutW(self.dc, self.x(x), self.y(y), chars.as_ptr(), n as i32);
            }
        }
    }
    fn field(&self, x: i32, y: i32, size: i32, data: &[u32; MAP * MAP]) {
        let info = [40, MAP as i32, -(MAP as i32), 0x200001, 0, 0, 0, 0, 0, 0];
        unsafe {
            StretchDIBits(
                self.dc,
                self.x(x),
                self.y(y),
                self.x(size),
                self.y(size),
                0,
                0,
                MAP as i32,
                MAP as i32,
                data.as_ptr(),
                info.as_ptr(),
                0,
                0xcc0020,
            );
        }
    }
}

fn paint(hwnd: H, ui: &mut Ui, w: i32, h: i32) {
    unsafe {
        let target = GetDC(hwnd);
        let dc = CreateCompatibleDC(target);
        let bmp = CreateCompatibleBitmap(target, w, h);
        let old = SelectObject(dc, bmp);
        SetBkMode(dc, 1);
        let fonts =
            [(13, 400, c"Consolas"), (14, 400, c"Segoe UI"), (16, 600, c"Segoe UI"), (24, 700, c"Consolas")]
                .map(|(size, weight, face)| {
                    let height = (size * w / W).min(size * h / HGT).max(9);
                    CreateFontA(-height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr())
                });
        let original = SelectObject(dc, fonts[0]);
        ui.draw(&Gdi { dc, width: w, height: h, fonts });
        BitBlt(target, 0, 0, w, h, dc, 0, 0, 0xcc0020);
        SelectObject(dc, original);
        for f in fonts {
            DeleteObject(f);
        }
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(hwnd, target);
    }
}

#[repr(C)]
struct Dialog {
    size: u32,
    owner: H,
    instance: H,
    filter: *const u16,
    custom: Ptr,
    max: u32,
    index: u32,
    file: *mut u16,
    cap: u32,
    title: Ptr,
    title_cap: u32,
    dir: Ptr,
    caption: Ptr,
    flags: u32,
    offset: u16,
    ext_offset: u16,
    ext: *const u16,
    data: H,
    hook: Ptr,
    template: Ptr,
    reserved: Ptr,
    reserved2: u32,
    flags_ex: u32,
}
#[link(name = "comdlg32", kind = "raw-dylib")]
unsafe extern "system" {
    fn GetOpenFileNameW(d: &mut Dialog) -> i32;
    fn GetSaveFileNameW(d: &mut Dialog) -> i32;
}
struct Window(H);
impl Documents for Window {
    fn choose(&self, action: FileAction) -> Option<Path> {
        let open = action == FileAction::Open || action == FileAction::Engine;
        let wav = action == FileAction::Export;
        let mut file = [0; 1024];
        let filter = wide::<64>(if action == FileAction::Engine {
            "Trusted OpenDAW engine (*.dll)\0*.dll\0"
        } else if wav {
            "Stereo wave (*.wav)\0*.wav\0"
        } else {
            "OpenDAW project (*.odaw)\0*.odaw\0"
        });
        let ext = wide::<8>(if action == FileAction::Engine {
            "dll"
        } else if wav {
            "wav"
        } else {
            "odaw"
        });
        unsafe {
            let mut d: Dialog = core::mem::zeroed();
            d.size = size_of::<Dialog>() as u32;
            d.owner = self.0;
            d.filter = filter.as_ptr();
            d.ext = ext.as_ptr();
            d.file = file.as_mut_ptr();
            d.cap = file.len() as u32;
            d.flags = 0x8080c | if open { 0x1000 } else { 2 };
            let ok = if open { GetOpenFileNameW(&mut d) } else { GetSaveFileNameW(&mut d) };
            (ok != 0).then_some(file)
        }
    }
    fn load_engine(&self, path: &Path) -> Result<Module> {
        #[link(name = "kernel32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn LoadLibraryExW(file: *const u16, reserved: H, flags: u32) -> H;
            fn GetProcAddress(handle: H, name: Text) -> *const ();
            fn FreeLibrary(handle: H) -> i32;
        }
        unsafe fn close(handle: usize) {
            unsafe {
                FreeLibrary(handle as H);
            }
        }
        unsafe {
            // Use the absolute picker path and resolve imports from System32.
            let handle = LoadLibraryExW(path.as_ptr(), 0, 0x800);
            if handle == 0 {
                return Err("Could not open processing engine");
            }
            let symbol = GetProcAddress(handle, c"opendaw_processor_v1".as_ptr());
            let entry = core::mem::transmute::<*const (), Option<engines::Entry>>(symbol);
            Module::bind(handle as usize, entry, close)
        }
    }
    fn read(&self, path: &Path) -> Result<Song> {
        let mut buf = [0; Song::SIZE + 1];
        let mut n = 0;
        unsafe {
            let f = CreateFileW(path.as_ptr(), 1 << 31, 1, null_mut(), 3, 128, 0);
            if f == -1 {
                return Err("Could not open project");
            }
            let ok = ReadFile(f, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n, null_mut());
            CloseHandle(f);
            if ok == 0 {
                return Err("Read failed");
            }
        }
        Song::decode(&buf[..n as usize])
    }
    fn write(&self, path: &Path, s: &Song, wav: Option<Processor>) -> Result<()> {
        // Write beside the destination, then replace it only after a successful close.
        let mut temp = *path;
        let len = path.iter().position(|&ch| ch == 0).unwrap();
        if len + 6 >= temp.len() {
            return Err("File name too long");
        }
        temp[len..len + 5].copy_from_slice(&wide::<5>(".tmp"));
        unsafe {
            let f = CreateFileW(temp.as_ptr(), 1 << 30, 0, null_mut(), 1, 128, 0);
            if f == -1 {
                return Err("Cannot create temporary file. Try another name.");
            }
            let send = |b: &[u8]| {
                let mut n = 0;
                if WriteFile(f, b.as_ptr(), b.len() as u32, &mut n, null_mut()) == 0 || n as usize != b.len()
                {
                    return Err("Disk write failed");
                }
                Ok(())
            };
            let result = encode(s, wav, send);
            let closed = CloseHandle(f);
            if result.is_err() || closed == 0 || MoveFileExW(temp.as_ptr(), path.as_ptr(), 9) == 0 {
                DeleteFileW(temp.as_ptr());
                return Err("Save failed. Original file preserved.");
            }
        }
        Ok(())
    }

    fn confirm_discard(&self) -> bool {
        unsafe {
            MessageBoxA(self.0, c"Discard your unsaved changes?".as_ptr(), c"Unsaved changes".as_ptr(), 0x134)
                == 6
        }
    }
}
fn run(hwnd: H) {
    let mut ui = Ui::new();
    ui.engines.publish(&ui.song);
    let audio_ready = start_audio();
    let mut last_step = u32::MAX;
    let mut last_fail = false;
    let mut dirty = true;
    let mut msg: Msg = unsafe { core::mem::zeroed() };
    loop {
        let mut rect = Rect::default();
        unsafe {
            GetClientRect(hwnd, &mut rect);
        }
        let (w, h) = (rect.r.max(1), rect.b.max(1));
        while unsafe { PeekMessageA(&mut msg, 0, 0, 0, 1) } != 0 {
            let x = (msg.l as i16) as i32 * W / w;
            let y = ((msg.l >> 16) as i16) as i32 * HGT / h;
            let ctrl = unsafe { GetKeyState(17) < 0 };
            let shift = unsafe { GetKeyState(16) < 0 };

            let event = match msg.id {
                0x100 if msg.w == 27 => Some(Input::Cancel),
                0x100 if msg.l & (1 << 30) == 0 || matches!(msg.w, 187 | 189) => {
                    let key = match msg.w {
                        36 => Key::Home,
                        38 => Key::Up,
                        40 => Key::Down,
                        96..=105 => Key::Char((b'0' + (msg.w - 96) as u8) as char),
                        187 => Key::Plus,
                        189 => Key::Minus,
                        k => Key::Char(char::from_u32(k as u32).unwrap_or('\0')),
                    };
                    Some(Input::Key(key, ctrl, shift))
                }
                0x201 | 0x204 => Some(Input::Down(x, y, msg.id == 0x204, ctrl)),
                0x200 if msg.w & 1 != 0 => Some(Input::Drag(x, y)),
                0x202 => Some(Input::Up(x, y)),
                0x20a => Some(Input::Scroll(if (msg.w >> 16) as i16 > 0 { 1 } else { -1 })),
                0x12 => return,
                _ => {
                    unsafe {
                        DispatchMessageA(&msg);
                    }
                    None
                }
            };
            if let Some(input) = event {
                let captured = ui.drag != A::None;
                if ui.input(&Window(hwnd), input) {
                    dirty = true;
                    // Play and audition must also wake a completely idle device.
                    if audio_ready != 0 {
                        unsafe { SetEvent(audio_ready) };
                    }
                }
                if !captured && ui.drag != A::None {
                    unsafe {
                        SetCapture(hwnd);
                    }
                }
                if captured && ui.drag == A::None {
                    unsafe {
                        ReleaseCapture();
                    }
                }
            }
        }
        if CLOSE.swap(false, Relaxed) && ui.discard(&Window(hwnd)) {
            return;
        }
        ui.engines.collect();
        let step = audio::STEP.load(Relaxed);
        let fail = audio::FAILED.load(Relaxed);
        if REDRAW.swap(false, Relaxed) || dirty || last_step != step || last_fail != fail {
            if dirty {
                unsafe {
                    SetWindowTextW(hwnd, ui.title().as_ptr());
                }
            }
            unsafe {
                GetClientRect(hwnd, &mut rect);
            }
            if rect.r > 0 && rect.b > 0 {
                paint(hwnd, &mut ui, rect.r, rect.b);
            }
            dirty = false;
            last_step = step;
            last_fail = fail;
        }
        unsafe {
            MsgWaitForMultipleObjectsEx(0, null_mut(), 16, 0x4ff, 4);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn start() -> ! {
    unsafe {
        SetProcessDPIAware();
        let inst = GetModuleHandleA(core::ptr::null());
        let name = c"OpenDAW.Native".as_ptr();
        let info = Class {
            style: 3,
            proc,
            extra: 0,
            win_extra: 0,
            instance: inst,
            icon: 0,
            cursor: LoadCursorA(0, 32512 as Text),
            bg: 0,
            menu: core::ptr::null(),
            name,
        };
        if RegisterClassA(&info) == 0 {
            ExitProcess(1);
        }
        let sw = GetSystemMetrics(0);
        let sh = GetSystemMetrics(1);
        let w = (sw - 50).min((sh - 130) * W / HGT).min(1500).max(680);
        let h = w * HGT / W + 38;
        let hwnd = CreateWindowExA(
            0,
            name,
            c"after-hours.od".as_ptr(),
            0x00cf0000,
            (sw - w) / 2,
            (sh - h) / 2,
            w,
            h,
            0,
            0,
            inst,
            null_mut(),
        );
        if hwnd == 0 {
            ExitProcess(1);
        }
        // Ask for a dark frame before showing the window. Older hosts can
        // ignore DWMWA_USE_IMMERSIVE_DARK_MODE and keep the system frame.
        DwmSetWindowAttribute(hwnd, 20, &1, 4);
        ShowWindow(hwnd, 5);
        run(hwnd);
        ExitProcess(0)
    }
}
#[repr(C, packed(2))]
struct Format {
    tag: u16,
    channels: u16,
    rate: u32,
    bytes: u32,
    align: u16,
    bits: u16,
    extra: u16,
}
#[repr(C)]
struct Header {
    data: Ptr,
    len: u32,
    recorded: u32,
    user: usize,
    flags: u32,
    loops: u32,
    next: Ptr,
    reserved: usize,
}
#[link(name = "winmm", kind = "raw-dylib")]
unsafe extern "system" {
    fn waveOutOpen(out: *mut H, device: u32, format: &Format, cb: usize, instance: usize, flags: u32) -> u32;
    fn waveOutPrepareHeader(out: H, h: *mut Header, len: u32) -> u32;
    fn waveOutWrite(out: H, h: *mut Header, len: u32) -> u32;
    fn waveOutReset(out: H) -> u32;
    fn waveOutUnprepareHeader(out: H, h: *mut Header, len: u32) -> u32;
    fn waveOutClose(out: H) -> u32;
}
#[link(name = "avrt", kind = "raw-dylib")]
unsafe extern "system" {
    fn AvSetMmThreadCharacteristicsA(task: Text, index: &mut u32) -> H;
    fn AvRevertMmThreadCharacteristics(handle: H) -> i32;
}
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateThread(
        attr: Ptr,
        size: usize,
        entry: extern "system" fn(Ptr) -> u32,
        arg: Ptr,
        flags: u32,
        id: Ptr,
    ) -> H;
    fn CreateEventW(attr: Ptr, manual: i32, initial: i32, name: *const u16) -> H;
    fn SetEvent(event: H) -> i32;
    fn WaitForSingleObject(handle: H, ms: u32) -> u32;
}

fn start_audio() -> H {
    // The editor and waveOut signal the same auto-reset event. The worker is
    // its only waiter. The handle stays valid for the lifetime of the app.
    unsafe {
        let ready = CreateEventW(null_mut(), 0, 0, core::ptr::null());
        if ready != 0 {
            let thread = CreateThread(null_mut(), 2 << 20, worker, ready as Ptr, 0, null_mut());
            if thread != 0 {
                CloseHandle(thread);
                return ready;
            }
            CloseHandle(ready);
        }
    }
    audio::FAILED.store(true, Relaxed);
    0
}
extern "system" fn worker(ready: Ptr) -> u32 {
    if output(ready as H).is_err() {
        audio::FAILED.store(true, Relaxed);
    }
    0
}
fn output(ready: H) -> Result<()> {
    // Six 8 ms blocks leave room for grouped completions and scheduler jitter.
    const N: usize = 384;
    const QUEUE: usize = 6;
    const CALLBACK_EVENT: u32 = 0x0005_0000;
    const WHDR_INQUEUE: u32 = 0x10;
    const SIZE: u32 = size_of::<Header>() as u32;
    let format = Format {
        tag: 3,
        channels: 2,
        rate: manifold::RATE,
        bytes: manifold::RATE * 8,
        align: 8,
        bits: 32,
        extra: 0,
    };
    let mut dev = 0;
    let mut samples = [[[0f32; 2]; N]; QUEUE];
    let mut headers: [Header; QUEUE] = unsafe { core::mem::zeroed() };
    let mut player = audio::Player::new();
    let mut index = 0;
    unsafe {
        if waveOutOpen(&mut dev, u32::MAX, &format, ready as usize, 0, CALLBACK_EVENT) != 0 {
            return Err("Audio device unavailable");
        }
        for i in 0..QUEUE {
            let h = &mut headers[i];
            h.data = samples[i].as_mut_ptr().cast();
            h.len = (N * 8) as u32;
            if waveOutPrepareHeader(dev, h, SIZE) != 0 {
                for prior in &mut headers[..i] {
                    waveOutUnprepareHeader(dev, prior, SIZE);
                }
                waveOutClose(dev);
                return Err("Audio buffer unavailable");
            }
        }
    }
    // Scheduling priority is optional. The event path also works without MMCSS.
    let task = unsafe { AvSetMmThreadCharacteristicsA(c"Audio".as_ptr(), &mut 0) };
    loop {
        let header = &raw mut headers[index];
        // Completions can coalesce. Refill every returned buffer in FIFO order
        // before waiting again. Never advance transport into a device-owned block.
        let queued = unsafe { core::ptr::read_volatile(&raw const (*header).flags) } & WHDR_INQUEUE != 0;
        if queued || !player.fill(&mut samples[index]) {
            if unsafe { WaitForSingleObject(ready, u32::MAX) } != 0 {
                break;
            }
            continue;
        }
        if unsafe { waveOutWrite(dev, header, SIZE) } != 0 {
            break;
        }
        index = (index + 1) % QUEUE;
    }
    // On failure, reclaim all buffers before their backing storage goes away.
    audio::FAILED.store(true, Relaxed);
    unsafe {
        if task != 0 {
            AvRevertMmThreadCharacteristics(task);
        }
        if waveOutReset(dev) != 0 {
            // A failing driver may still own the buffers. Keep them alive
            // until their completion events arrive or the app exits.
            for i in 0..QUEUE {
                while core::ptr::read_volatile(&raw const headers[i].flags) & WHDR_INQUEUE != 0 {
                    WaitForSingleObject(ready, u32::MAX);
                }
            }
        }
        for h in &mut headers {
            waveOutUnprepareHeader(dev, h, SIZE);
        }
        waveOutClose(dev);
    }
    Err("Audio output stopped")
}

impl Canvas for Gdi {
    fn submit(&self, command: Draw<'_>) {
        match command {
            Draw::Rect(x, y, w, h, c) => self.rect(x, y, w, h, c),
            Draw::Text(x, y, s, size, color) => self.text(x, y, s, size, color),
            Draw::Field(x, y, size, data) => self.field(x, y, size, data),
        }
    }
}
