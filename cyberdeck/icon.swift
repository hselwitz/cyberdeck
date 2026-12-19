import AppKit

func ink(_ rgb: Int) -> NSColor {
    let channels = [16,8,0].map { CGFloat((rgb >> $0) & 255) / 255 }
    return NSColor(srgbRed: channels[0], green: channels[1], blue: channels[2], alpha: 1)
}

func draw(_ size: Int, _ file: String) throws {
    let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
    let ctx = NSGraphicsContext.current!.cgContext
    let scale = CGFloat(size) / 1024
    ctx.scaleBy(x: scale, y: scale)
    func square(_ inset: CGFloat, _ radius: CGFloat, _ a: Int, _ b: Int) {
        let rect = NSRect(x: inset,y: inset,width: 1024-inset*2,height: 1024-inset*2)
        let path = NSBezierPath(roundedRect: rect,xRadius: radius,yRadius: radius)
        NSGradient(starting: ink(a), ending: ink(b))!.draw(in: path, angle: -75)
    }
    square(100,186,0x637480,0x090d11)
    square(107,179,0x29353e,0x0a1016)
    square(135,153,0x101920,0x34414b)
    square(138,150,0x19232d,0x0c1219)
    func plate(_ points: [(Int,Int)], _ a: Int, _ b: Int) {
        let p = NSBezierPath()
        for (i, xy) in points.enumerated() {
            let v = NSPoint(x: xy.0,y: xy.1)
            if i == 0 { p.move(to:v) } else { p.line(to:v) }
        }
        p.close()
        NSGradient(starting:ink(a),ending:ink(b))!.draw(in:p,angle:-70)
    }
    // Machined open C with a floating return bar.
    plate([(244,382),(244,642),(374,772),(780,772),(780,651),(429,651),
           (369,591),(369,433),(429,373),(780,373),(780,252),(374,252)],0xf3faff,0x94aab9)
    plate([(460,460),(564,564),(780,564),(780,460)],0xa8fff0,0x2bd5cd)
    NSGraphicsContext.current = nil
    try image.representation(using:.png,properties:[:])!.write(to:URL(fileURLWithPath:file))
}
for n in [16,32,128,256,512] {
    let base = CommandLine.arguments[1]+"/icon_\(n)x\(n)"
    try draw(n,base+".png")
    try draw(2*n,base+"@2x.png")
}
