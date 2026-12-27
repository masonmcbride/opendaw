// Apple Silicon host. Send typed Objective-C messages using the arm64 ABI.
// NSView only translates events and paints the shared stream of Draw commands.
use super::*;
use core::cell::Cell;
use core::ffi::{c_char, c_void};
use core::ptr::null_mut;

type Id = *mut c_void;
type Str = *const c_char;
#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
#[repr(C)]
struct Range {
    start: usize,
    count: usize,
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: Str) -> Id;
    fn objc_allocateClassPair(base: Id, name: Str, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn class_addMethod(class: Id, sel: Id, method: *const (), types: Str) -> bool;
    fn sel_registerName(name: Str) -> Id;
    fn objc_msgSend();
}
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSAppearanceNameDarkAqua: Id;
    static NSFontAttributeName: Id;
    static NSForegroundColorAttributeName: Id;
}
#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataCreate(allocator: Id, bytes: *const u8, len: isize) -> Id;
    fn CFRelease(value: Id);
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGContextScaleCTM(c: Id, x: f64, y: f64);
    fn CGContextTranslateCTM(c: Id, x: f64, y: f64);
    fn CGContextSetRGBFillColor(c: Id, r: f64, g: f64, b: f64, a: f64);
    fn CGContextFillRect(c: Id, r: Rect);
    fn CGContextSaveGState(c: Id);
    fn CGContextRestoreGState(c: Id);
    fn CGContextDrawImage(c: Id, r: Rect, image: Id);
    fn CGColorSpaceCreateDeviceRGB() -> Id;
    fn CGColorSpaceRelease(cs: Id);
    fn CGDataProviderCreateWithCFData(data: Id) -> Id;
    fn CGDataProviderRelease(p: Id);
    fn CGImageCreate(
        w: usize,
        h: usize,
        component: usize,
        bits: usize,
        row: usize,
        cs: Id,
        flags: u32,
        p: Id,
        decode: Id,
        interpolate: bool,
        intent: i32,
    ) -> Id;
    fn CGImageRelease(i: Id);
}
#[link(name = "System")]
unsafe extern "C" {
    fn abort() -> !;
    fn open(name: Str, flags: i32, ...) -> i32;
    fn close(fd: i32) -> i32;
    fn read(fd: i32, bytes: *mut u8, len: usize) -> isize;
    fn write(fd: i32, bytes: *const u8, len: usize) -> isize;
    fn mkstemp(path: *mut c_char) -> i32;
    fn rename(from: Str, to: Str) -> i32;
    fn unlink(path: Str) -> i32;
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { abort() }
}

macro_rules! msg {
    ($object:expr,$sel:literal,$ret:ty $(,$ty:ty => $arg:expr)* $(,)?)=>{
        {
            // objc_msgSend must have the exact argument and return types of the method.
            let call: unsafe extern "C" fn(Id,Id,$($ty),*)->$ret =
                core::mem::transmute(objc_msgSend as *const ());
            call($object,sel_registerName($sel.as_ptr()),$($arg),*)
        }
    };
}
macro_rules! class {
    ($s:literal) => {
        objc_getClass($s.as_ptr())
    };
}
fn string(text: &str) -> Id {
    unsafe {
        // UI labels are UTF-8 and may be borrowed from a short-lived formatter.
        let s = msg!(class!(c"NSString"), c"alloc", Id);
        let s =
            msg!(s,c"initWithBytes:length:encoding:",Id,*const u8=>text.as_ptr(),usize=>text.len(),usize=>4);
        msg!(s, c"autorelease", Id)
    }
}
fn path_string(path: &[u16]) -> Id {
    let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    unsafe {
        msg!(class!(c"NSString"),c"stringWithCharacters:length:",Id,*const u16=>path.as_ptr(),usize=>len)
    }
}

struct Panels;
impl Documents for Panels {
    fn confirm_discard(&self) -> bool {
        unsafe {
            let alert = msg!(class!(c"NSAlert"), c"new", Id);
            msg!(alert,c"setMessageText:",(),Id=>string("Discard your unsaved changes?"));
            msg!(alert,c"addButtonWithTitle:",Id,Id=>string("Cancel"));
            msg!(alert,c"addButtonWithTitle:",Id,Id=>string("Discard"));
            let discard = msg!(alert, c"runModal", isize) == 1001;
            msg!(alert, c"release", ());
            discard
        }
    }
    fn choose(&self, action: FileAction) -> Option<Path> {
        let opening = action == FileAction::Open || action == FileAction::Engine;
        let wav = action == FileAction::Export;
        unsafe {
            let panel = if opening {
                msg!(class!(c"NSOpenPanel"), c"openPanel", Id)
            } else {
                msg!(class!(c"NSSavePanel"), c"savePanel", Id)
            };
            let ext = string(if action == FileAction::Engine {
                "dylib"
            } else if wav {
                "wav"
            } else {
                "odaw"
            });
            let types = msg!(class!(c"NSArray"),c"arrayWithObject:",Id,Id=>ext);
            msg!(panel,c"setAllowedFileTypes:",(),Id=>types);
            if !opening {
                msg!(panel,c"setNameFieldStringValue:",(),Id=>string(if wav {"Mix.wav"}else{"Untitled.odaw"}));
            }
            if msg!(panel, c"runModal", isize) != 1 {
                return None;
            }
            let path = msg!(msg!(panel, c"URL", Id), c"path", Id);
            let len = msg!(path, c"length", usize);
            let mut out = [0; 1024];
            if len == 0 || len >= out.len() {
                return None;
            }
            msg!(path,c"getCharacters:range:",(),*mut u16=>out.as_mut_ptr(),Range=>Range{start:0,count:len});
            Some(out)
        }
    }
    fn load_engine(&self, path: &Path) -> Result<Module> {
        unsafe extern "C" {
            fn dlopen(name: Str, flags: i32) -> Id;
            fn dlsym(handle: Id, name: Str) -> *const ();
            fn dlclose(handle: Id) -> i32;
        }
        unsafe fn close(handle: usize) {
            unsafe {
                dlclose(handle as Id);
            }
        }
        unsafe {
            let name = msg!(path_string(path), c"fileSystemRepresentation", Str);
            let handle = dlopen(name, 2 | 4 | 0x100); // NOW | LOCAL | FIRST
            if handle.is_null() {
                return Err("Could not open processing engine");
            }
            let symbol = dlsym(handle, c"opendaw_processor_v1".as_ptr());
            let entry = core::mem::transmute::<*const (), Option<engines::Entry>>(symbol);
            Module::bind(handle as usize, entry, close)
        }
    }
    fn read(&self, path: &Path) -> Result<Song> {
        let mut bytes = [0; Song::SIZE + 1];
        let mut len = 0;
        unsafe {
            let fd = open(msg!(path_string(path), c"fileSystemRepresentation", Str), 0);
            if fd < 0 {
                return Err("Could not open project");
            }
            while len < bytes.len() {
                let n = read(fd, bytes[len..].as_mut_ptr(), bytes.len() - len);
                if n < 0 {
                    close(fd);
                    return Err("Read failed");
                }
                if n == 0 {
                    break;
                }
                len += n as usize;
            }
            close(fd);
        }
        Song::decode(&bytes[..len])
    }
    fn write(&self, path: &Path, s: &Song, wav: Option<Processor>) -> Result<()> {
        unsafe {
            let dest = msg!(path_string(path), c"fileSystemRepresentation", Str);
            let bytes = core::ffi::CStr::from_ptr(dest).to_bytes();
            let mut temp = [0u8; 1024];
            let suffix = b".XXXXXX";
            if bytes.len() + suffix.len() >= temp.len() {
                return Err("File name too long");
            }
            temp[..bytes.len()].copy_from_slice(bytes);
            temp[bytes.len()..bytes.len() + suffix.len()].copy_from_slice(suffix);
            let fd = mkstemp(temp.as_mut_ptr().cast());
            if fd < 0 {
                return Err("Cannot create temporary file");
            }
            let send = |mut data: &[u8]| {
                while !data.is_empty() {
                    let n = write(fd, data.as_ptr(), data.len());
                    if n <= 0 {
                        return Err("Disk write failed");
                    }
                    data = &data[n as usize..];
                }
                Ok(())
            };
            let result = encode(s, wav, send);
            if close(fd) != 0 || result.is_err() || rename(temp.as_ptr().cast(), dest) != 0 {
                unlink(temp.as_ptr().cast());
                return Err("Save failed. Original file preserved.");
            }
        }
        Ok(())
    }
}
struct Quartz<'a> {
    dc: Id,
    image: &'a Cell<Id>,
    fonts: [Id; 4],
}
fn create_image(data: &[u32; MAP * MAP]) -> Id {
    unsafe {
        let space = CGColorSpaceCreateDeviceRGB();
        let copy = CFDataCreate(null_mut(), data.as_ptr().cast(), (MAP * MAP * 4) as isize);
        let pixels = CGDataProviderCreateWithCFData(copy);
        let image = CGImageCreate(MAP, MAP, 8, 32, MAP * 4, space, 0x2006, pixels, null_mut(), true, 0);
        CGDataProviderRelease(pixels);
        CFRelease(copy);
        CGColorSpaceRelease(space);
        assert!(!image.is_null());
        image
    }
}
fn rgb(c: u32) -> (f64, f64, f64) {
    let component = |shift: u32| ((c >> shift) & 255) as f64 / 255.;
    (component(16), component(8), component(0))
}
impl Canvas for Quartz<'_> {
    fn submit(&self, command: Draw<'_>) {
        let dc = self.dc;
        unsafe {
            match command {
                Draw::Rect(x, y, w, h, color) => {
                    let (r, g, b) = rgb(color);
                    CGContextSetRGBFillColor(dc, r, g, b, 1.);
                    CGContextFillRect(dc, Rect { x: x as f64, y: y as f64, w: w as f64, h: h as f64 });
                }
                Draw::Text(x, y, text, size, color) => {
                    let (r, g, b) = rgb(color);
                    let ink = msg!(class!(c"NSColor"),c"colorWithSRGBRed:green:blue:alpha:",Id,
                        f64=>r,f64=>g,f64=>b,f64=>1.);
                    let attrs = msg!(class!(c"NSDictionary"),c"dictionaryWithObjects:forKeys:count:",Id,
                        *const Id=>[self.fonts[size],ink].as_ptr(),
                        *const Id=>[NSFontAttributeName,NSForegroundColorAttributeName].as_ptr(),usize=>2);
                    msg!(string(text),c"drawAtPoint:withAttributes:",(),
                        Point=>Point{x:x as f64,y:y as f64},Id=>attrs);
                }
                Draw::Field(x, y, size, data) => {
                    if self.image.get().is_null() {
                        self.image.set(create_image(data));
                    }
                    CGContextSaveGState(dc);
                    CGContextTranslateCTM(dc, x as f64, (y + size) as f64);
                    CGContextScaleCTM(dc, 1., -1.);
                    CGContextDrawImage(
                        dc,
                        Rect { x: 0., y: 0., w: size as f64, h: size as f64 },
                        self.image.get(),
                    );
                    CGContextRestoreGState(dc);
                }
            }
        }
    }
}

// Only the main AppKit thread can access the editor. Native panels can run a
// nested event loop, so suspend access while a callback already holds the editor.
struct App {
    ui: Ui,
    image: Cell<Id>,
    last_step: u32,
    failed: bool,
}
static mut ACTIVE: *mut App = null_mut();
fn with_app<T>(fallback: T, f: impl FnOnce(&mut App) -> T) -> T {
    unsafe {
        let ptr = core::ptr::replace(&raw mut ACTIVE, null_mut());
        if ptr.is_null() {
            return fallback;
        }
        let result = f(&mut *ptr);
        ACTIVE = ptr;
        result
    }
}

extern "C" fn draw(view: Id, _: Id, _: Rect) {
    with_app((), |a| unsafe {
        let bounds = msg!(view, c"bounds", Rect);
        let ctx = msg!(class!(c"NSGraphicsContext"), c"currentContext", Id);
        let dc = msg!(ctx, c"CGContext", Id);
        let fonts = [(12., 0., true), (13., 0., false), (15., 0.3, false), (22., 0.4, true)].map(
            |(size, weight, mono)| {
                if mono {
                    msg!(class!(c"NSFont"),c"monospacedSystemFontOfSize:weight:",Id,f64=>size,f64=>weight)
                } else {
                    msg!(class!(c"NSFont"),c"systemFontOfSize:weight:",Id,f64=>size,f64=>weight)
                }
            },
        );
        CGContextSaveGState(dc);
        CGContextScaleCTM(dc, bounds.w / W as f64, bounds.h / HGT as f64);
        a.ui.draw(&Quartz { dc, fonts, image: &a.image });
        CGContextRestoreGState(dc);
    });
}
fn dispatch(view: Id, input: Input) -> bool {
    with_app(false, |a| unsafe {
        let window = msg!(view, c"window", Id);
        if !a.ui.input(&Panels, input) {
            return false;
        }
        msg!(window,c"setTitle:",(),Id=>path_string(&a.ui.title()));
        msg!(view,c"setNeedsDisplay:",(),bool=>true);
        true
    })
}
extern "C" fn pointer(view: Id, _: Id, event: Id) {
    unsafe {
        let point = msg!(event, c"locationInWindow", Point);
        let p = msg!(view,c"convertPoint:fromView:",Point,Point=>point,Id=>null_mut());
        let bounds = msg!(view, c"bounds", Rect);
        let x = (p.x * W as f64 / bounds.w.max(1.)) as i32;
        let y = (p.y * HGT as f64 / bounds.h.max(1.)) as i32;
        let command = msg!(event, c"modifierFlags", usize) & (1 << 20) != 0;
        let input = match msg!(event, c"type", usize) {
            1 => Input::Down(x, y, false, command),
            2 => Input::Up(x, y),
            3 => Input::Down(x, y, true, false),
            6 => Input::Drag(x, y),
            22 => {
                let delta = msg!(event, c"scrollingDeltaY", f64);
                if delta == 0. {
                    return;
                }
                Input::Scroll(if delta > 0. { 1 } else { -1 })
            }
            _ => return,
        };
        dispatch(view, input);
    }
}
fn key(view: Id, event: Id) -> bool {
    unsafe {
        let flags = msg!(event, c"modifierFlags", usize);
        let chars = msg!(event, c"charactersIgnoringModifiers", Id);
        if msg!(chars, c"length", usize) == 0 {
            return false;
        }
        let ch = msg!(chars,c"characterAtIndex:",u16,usize=>0);
        let key = match ch {
            27 => return dispatch(view, Input::Cancel),
            0xf729 => Key::Home,
            0xf700 => Key::Up,
            0xf701 => Key::Down,
            43 | 61 => Key::Plus,
            45 | 95 => Key::Minus,
            0..=127 => Key::Char((ch as u8).to_ascii_uppercase() as char),
            _ => return false,
        };
        if msg!(event, c"isARepeat", bool) && !matches!(key, Key::Plus | Key::Minus) {
            return true;
        }
        dispatch(view, Input::Key(key, flags & (1 << 20) != 0, flags & (1 << 17) != 0))
    }
}
extern "C" fn key_down(view: Id, _: Id, event: Id) {
    key(view, event);
}
extern "C" fn equivalent(view: Id, _: Id, event: Id) -> bool {
    let flags = unsafe { msg!(event, c"modifierFlags", usize) };
    flags & (1 << 20) != 0 && key(view, event)
}
extern "C" fn tick(view: Id, _: Id, _: Id) {
    with_app((), |a| unsafe {
        a.ui.engines.collect();
        let step = audio::STEP.load(Relaxed);
        let failed = audio::FAILED.load(Relaxed);
        if a.last_step != step || a.failed != failed {
            a.last_step = step;
            a.failed = failed;
            msg!(view,c"setNeedsDisplay:",(),bool=>true);
        }
    });
}
extern "C" fn yes(_: Id, _: Id) -> bool {
    true
}
extern "C" fn should_close(_: Id, _: Id, _: Id) -> bool {
    with_app(false, |a| {
        if !a.ui.discard(&Panels) {
            return false;
        }
        // The closing window already prompted. Avoid a second prompt on termination.
        a.ui.saved = a.ui.song;
        true
    })
}
extern "C" fn will_close(_: Id, _: Id, _: Id) {
    unsafe {
        msg!(msg!(class!(c"NSApplication"),c"sharedApplication",Id),c"terminate:",(),Id=>null_mut());
    }
}
extern "C" fn terminate(_: Id, _: Id, _: Id) -> usize {
    with_app(0, |a| if a.ui.discard(&Panels) { 1 } else { 0 })
}

fn view_class() -> Id {
    unsafe {
        let cls = objc_allocateClassPair(class!(c"NSView"), c"OpenDAWView".as_ptr(), 0);
        assert!(!cls.is_null());
        macro_rules! method {
            ($name:literal,$fun:ident,$sig:literal) => {
                assert!(class_addMethod(
                    cls,
                    sel_registerName($name.as_ptr()),
                    $fun as *const (),
                    $sig.as_ptr()
                ));
            };
        }
        method!(c"isFlipped", yes, c"B@:");
        method!(c"acceptsFirstResponder", yes, c"B@:");
        method!(c"drawRect:", draw, c"v@:{CGRect={CGPoint=dd}{CGSize=dd}}");
        method!(c"mouseDown:", pointer, c"v@:@");
        method!(c"mouseDragged:", pointer, c"v@:@");
        method!(c"mouseUp:", pointer, c"v@:@");
        method!(c"rightMouseDown:", pointer, c"v@:@");
        method!(c"scrollWheel:", pointer, c"v@:@");
        method!(c"keyDown:", key_down, c"v@:@");
        method!(c"performKeyEquivalent:", equivalent, c"B@:@");
        method!(c"refresh:", tick, c"v@:@");
        method!(c"windowShouldClose:", should_close, c"B@:@");
        method!(c"windowWillClose:", will_close, c"v@:@");
        method!(c"applicationShouldTerminate:", terminate, c"Q@:@");
        objc_registerClassPair(cls);
        cls
    }
}

// AudioQueue owns its interleaved float buffers. Its serial callbacks are the
// sole consumer of Player, including preview voices and transport changes.
const FRAMES: usize = 384;
const BYTES: u32 = (FRAMES * 8) as u32;
#[repr(C)]
struct Format {
    rate: f64,
    format: u32,
    flags: u32,
    packet: u32,
    frames: u32,
    bytes: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}
#[repr(C)]
struct Buffer {
    capacity: u32,
    data: *mut [[f32; 2]; FRAMES],
    size: u32,
}
#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewOutput(
        format: &Format,
        callback: extern "C" fn(Id, Id, *mut Buffer),
        user: Id,
        loop_ref: Id,
        mode: Id,
        flags: u32,
        queue: &mut Id,
    ) -> i32;
    fn AudioQueueAllocateBuffer(queue: Id, bytes: u32, buf: &mut *mut Buffer) -> i32;
    fn AudioQueueEnqueueBuffer(queue: Id, buf: *mut Buffer, n: u32, packets: Id) -> i32;
    fn AudioQueueStart(queue: Id, time: Id) -> i32;
    fn AudioQueueDispose(queue: Id, immediate: bool) -> i32;
}
extern "C" fn fill(user: Id, queue: Id, buf: *mut Buffer) {
    unsafe {
        let player = &mut *user.cast::<audio::Player>();
        player.fill(&mut *(*buf).data);
        (*buf).size = BYTES;
        if AudioQueueEnqueueBuffer(queue, buf, 0, null_mut()) != 0 {
            audio::FAILED.store(true, Relaxed);
        }
    }
}
fn output(player: *mut audio::Player) -> Id {
    let mut queue = null_mut();
    let format = Format {
        rate: manifold::RATE as f64,
        format: u32::from_be_bytes(*b"lpcm"),
        flags: 1 | 8,
        packet: 8,
        frames: 1,
        bytes: 8,
        channels: 2,
        bits: 32,
        reserved: 0,
    };
    unsafe {
        if AudioQueueNewOutput(&format, fill, player.cast(), null_mut(), null_mut(), 0, &mut queue) != 0 {
            return null_mut();
        }
        for _ in 0..3 {
            let mut buf = null_mut();
            if AudioQueueAllocateBuffer(queue, BYTES, &mut buf) != 0 {
                AudioQueueDispose(queue, true);
                return null_mut();
            }
            fill(player.cast(), queue, buf);
        }
        if AudioQueueStart(queue, null_mut()) != 0 {
            AudioQueueDispose(queue, true);
            return null_mut();
        }
    }
    queue
}

fn menu(app: Id) {
    unsafe {
        let bar = msg!(class!(c"NSMenu"), c"new", Id);
        let root = msg!(class!(c"NSMenuItem"), c"new", Id);
        let items = msg!(class!(c"NSMenu"), c"new", Id);
        msg!(bar,c"addItem:",(),Id=>root);
        msg!(root,c"setSubmenu:",(),Id=>items);
        for (title, selector, shortcut) in [
            ("Close", c"performClose:", "w"),
            ("Hide OpenDAW", c"hide:", "h"),
            ("Quit OpenDAW", c"terminate:", "q"),
        ] {
            msg!(items,c"addItemWithTitle:action:keyEquivalent:",Id,
                Id=>string(title),Id=>sel_registerName(selector.as_ptr()),Id=>string(shortcut));
        }
        msg!(app,c"setMainMenu:",(),Id=>bar);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn main() -> i32 {
    let mut state = App { ui: Ui::new(), image: Cell::new(null_mut()), last_step: 0, failed: false };
    let mut player = audio::Player::new();
    unsafe {
        let pool = msg!(class!(c"NSAutoreleasePool"), c"new", Id);
        let app = msg!(class!(c"NSApplication"), c"sharedApplication", Id);
        msg!(app,c"setActivationPolicy:",bool,isize=>0);
        let dark = msg!(class!(c"NSAppearance"),c"appearanceNamed:",Id,Id=>NSAppearanceNameDarkAqua);
        msg!(app,c"setAppearance:",(),Id=>dark);
        menu(app);
        let screen = msg!(class!(c"NSScreen"), c"mainScreen", Id);
        let area = msg!(screen, c"visibleFrame", Rect);
        let scale = ((area.w - 48.) / W as f64).min((area.h - 64.) / HGT as f64).min(1.25);
        let frame = Rect { x: 0., y: 0., w: W as f64 * scale, h: HGT as f64 * scale };
        let window = msg!(class!(c"NSWindow"), c"alloc", Id);
        let window = msg!(window,c"initWithContentRect:styleMask:backing:defer:",Id,
            Rect=>frame,usize=>15,usize=>2,bool=>false);
        let view = msg!(msg!(view_class(),c"alloc",Id),c"initWithFrame:",Id,Rect=>frame);
        msg!(window,c"setTitle:",(),Id=>path_string(&state.ui.title()));
        msg!(window,c"setContentView:",(),Id=>view);
        msg!(window,c"setDelegate:",(),Id=>view);
        msg!(app,c"setDelegate:",(),Id=>view);
        msg!(window,c"makeFirstResponder:",bool,Id=>view);
        msg!(window, c"center", ());

        state.ui.engines.publish(&state.ui.song);
        let queue = output(&raw mut player);
        audio::FAILED.store(queue.is_null(), Relaxed);
        ACTIVE = &raw mut state;
        msg!(window,c"makeKeyAndOrderFront:",(),Id=>null_mut());
        msg!(app,c"activateIgnoringOtherApps:",(),bool=>true);
        msg!(class!(c"NSTimer"),c"scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:",Id,
            f64=>1./60.,Id=>view,Id=>sel_registerName(c"refresh:".as_ptr()),Id=>null_mut(),bool=>true);
        msg!(app, c"run", ());
        ACTIVE = null_mut();
        if !queue.is_null() {
            AudioQueueDispose(queue, true);
        }
        if !state.image.get().is_null() {
            CGImageRelease(state.image.get());
        }
        msg!(pool, c"drain", ());
    }
    0
}
