//! Images that Godot and the editor share on macOS: IOSurfaces, which Metal
//! writes and Core Animation shows without a copy.

use objc2::{AllocAnyThread, rc::Retained, runtime::ProtocolObject};
use objc2_foundation::{NSDictionary, NSNumber, NSString};
use objc2_io_surface::IOSurface;
use objc2_metal::{MTLDevice, MTLPixelFormat, MTLTexture, MTLTextureDescriptor, MTLTextureUsage};

pub type Surface = IOSurface;
/// A counted reference to an image.
pub type SharedImage = Retained<IOSurface>;

unsafe extern "C" {
    fn IOSurfaceLookup(id: u32) -> *mut IOSurface;
    fn IOSurfaceGetID(surface: &IOSurface) -> u32;
}

/// An RGBA image any process can open by ID. `IsGlobal` is deprecated and lets
/// every process read it: fine here, a product would pass a Mach port instead.
pub fn create_surface(width: u32, height: u32) -> (Retained<IOSurface>, u32) {
    let keys = [
        "IOSurfaceWidth",
        "IOSurfaceHeight",
        "IOSurfaceBytesPerElement",
        "IOSurfacePixelFormat",
        "IOSurfaceIsGlobal",
    ]
    .map(NSString::from_str);
    let mut values = [width, height, 4, u32::from_be_bytes(*b"RGBA")]
        .map(NSNumber::new_u32)
        .to_vec();
    values.push(NSNumber::new_bool(true)); // A plain 1 is ignored.
    let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<&objc2::runtime::AnyObject> = values.iter().map(|v| v.as_ref()).collect();
    let properties =
        NSDictionary::<NSString, objc2::runtime::AnyObject>::from_slices(&keys, &values);
    let surface: Option<Retained<IOSurface>> =
        unsafe { objc2::msg_send![IOSurface::alloc(), initWithProperties: &*properties] };
    let surface = surface.expect("IOSurface was not created");
    let id = unsafe { IOSurfaceGetID(&surface) };
    (surface, id)
}

pub fn open_surface(id: u32) -> Option<Retained<IOSurface>> {
    unsafe { Retained::from_raw(IOSurfaceLookup(id)) }
}

pub fn surface_texture(
    device: &ProtocolObject<dyn MTLDevice>,
    surface: &IOSurface,
    width: u32,
    height: u32,
) -> Retained<ProtocolObject<dyn MTLTexture>> {
    let descriptor = unsafe {
        MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::RGBA8Unorm,
            width as usize,
            height as usize,
            false,
        )
    };
    descriptor.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::RenderTarget);
    unsafe {
        objc2::msg_send![device, newTextureWithDescriptor: &*descriptor, iosurface: surface, plane: 0usize]
    }
}

/// One pixel as RGBA, read by the CPU. Proves what a finished image contains.
pub fn read_pixel(surface: &IOSurface, x: u32, y: u32) -> [u8; 4] {
    unsafe {
        let _: i32 =
            objc2::msg_send![surface, lockWithOptions: 1u32, seed: std::ptr::null_mut::<u32>()];
        let base: *const u8 = {
            let p: std::ptr::NonNull<std::ffi::c_void> = objc2::msg_send![surface, baseAddress];
            p.as_ptr().cast()
        };
        let stride: isize = objc2::msg_send![surface, bytesPerRow];
        let p = base.offset(y as isize * stride + x as isize * 4);
        let out = [*p, *p.add(1), *p.add(2), *p.add(3)];
        let _: i32 =
            objc2::msg_send![surface, unlockWithOptions: 1u32, seed: std::ptr::null_mut::<u32>()];
        out
    }
}

/// Writes a rectangle of packed RGBA8 rows into a shared image.
pub fn write_rgba(
    surface: &IOSurface,
    at: (usize, usize),
    size: (usize, usize),
    data: &[u8],
) -> bool {
    unsafe {
        let (width, height): (usize, usize) = (
            objc2::msg_send![surface, width],
            objc2::msg_send![surface, height],
        );
        let row_bytes = size.0 * 4;
        if row_bytes == 0
            || data.len() < row_bytes * size.1
            || at.0 + size.0 > width
            || at.1 + size.1 > height
        {
            return false;
        }
        let lock: i32 =
            objc2::msg_send![surface, lockWithOptions: 0u32, seed: std::ptr::null_mut::<u32>()];
        if lock != 0 {
            return false;
        }
        let base: *mut u8 = objc2::msg_send![surface, baseAddress];
        let stride: usize = objc2::msg_send![surface, bytesPerRow];
        for (row, pixels) in data.chunks_exact(row_bytes).take(size.1).enumerate() {
            let dest = base.add((at.1 + row) * stride + at.0 * 4);
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), dest, row_bytes);
        }
        let unlock: i32 =
            objc2::msg_send![surface, unlockWithOptions: 0u32, seed: std::ptr::null_mut::<u32>()];
        unlock == 0
    }
}

pub fn image_size(surface: &IOSurface) -> (usize, usize) {
    unsafe {
        (
            objc2::msg_send![surface, width],
            objc2::msg_send![surface, height],
        )
    }
}

/// The whole image as packed RGBA8 rows.
pub fn read_rgba(surface: &IOSurface) -> Vec<u8> {
    let (width, height) = image_size(surface);
    let mut pixels = Vec::with_capacity(width * height * 4);
    unsafe {
        let _: i32 =
            objc2::msg_send![surface, lockWithOptions: 1u32, seed: std::ptr::null_mut::<u32>()];
        let stride: usize = objc2::msg_send![surface, bytesPerRow];
        let base: std::ptr::NonNull<std::ffi::c_void> = objc2::msg_send![surface, baseAddress];
        for row in 0..height {
            let line = base.as_ptr().cast::<u8>().add(row * stride);
            pixels.extend_from_slice(std::slice::from_raw_parts(line, width * 4));
        }
        let _: i32 =
            objc2::msg_send![surface, unlockWithOptions: 1u32, seed: std::ptr::null_mut::<u32>()];
    }
    pixels
}
