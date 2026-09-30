// Render the standalone logo vector to a transparent 128-pixel PNG.
import AppKit
let icon = NSImage(contentsOfFile: CommandLine.arguments[1])!
let size = NSSize(width:128,height:128)
let rep = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:128,pixelsHigh:128,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current=NSGraphicsContext(bitmapImageRep:rep)
icon.draw(in:NSRect(origin:.zero,size:size))
NSGraphicsContext.restoreGraphicsState()
try rep.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:CommandLine.arguments[2]))
