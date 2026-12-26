// Temporary: what the runner's GPU offers.
import Foundation
import IOSurface
import Metal

for device in MTLCopyAllDevices() {
    print("metal device:", device.name, "low power:", device.isLowPower, "unified:", device.hasUnifiedMemory)
    for (name, family) in [("apple5", MTLGPUFamily.apple5), ("apple7", .apple7), ("apple8", .apple8), ("mac2", .mac2), ("metal3", .metal3)] {
        print("  family", name, device.supportsFamily(family))
    }
    print("  argument buffers tier:", device.argumentBuffersSupport.rawValue + 1)
}
guard let device = MTLCreateSystemDefaultDevice() else { print("no default Metal device"); exit(1) }
let surface = IOSurface(properties: [.width: 64, .height: 64, .bytesPerElement: 4, .pixelFormat: 0x42475241])
let descriptor = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: 64, height: 64, mipmapped: false)
descriptor.usage = [.renderTarget, .shaderRead]
let texture = surface.flatMap { device.makeTexture(descriptor: descriptor, iosurface: unsafeBitCast($0, to: IOSurfaceRef.self), plane: 0) }
print("texture on an IOSurface:", texture != nil)
if let texture, let surface, let queue = device.makeCommandQueue(), let buffer = queue.makeCommandBuffer() {
    let pass = MTLRenderPassDescriptor()
    pass.colorAttachments[0].texture = texture
    pass.colorAttachments[0].loadAction = .clear
    pass.colorAttachments[0].storeAction = .store
    pass.colorAttachments[0].clearColor = MTLClearColor(red: 1, green: 0, blue: 0, alpha: 1)
    buffer.makeRenderCommandEncoder(descriptor: pass)?.endEncoding()
    buffer.commit()
    buffer.waitUntilCompleted()
    surface.lock(options: .readOnly, seed: nil)
    let pixel = surface.baseAddress.assumingMemoryBound(to: UInt8.self)
    print("BGRA drawn by the GPU, read by the CPU:", pixel[0], pixel[1], pixel[2], pixel[3], "error:", String(describing: buffer.error))
    surface.unlock(options: .readOnly, seed: nil)
}
