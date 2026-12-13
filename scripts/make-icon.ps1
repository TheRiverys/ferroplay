# Dibuja el logotipo en assets\icon.png (ventana) y assets\icon.ico (ejecutable e instalador).
# Solo hace falta al cambiar el diseño. Las medidas son sobre 256×256; `paint_logo`, en src\widgets.rs,
# dibuja el mismo logotipo en la pantalla inicial.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$assets = Join-Path (Split-Path $PSScriptRoot) 'assets'

function New-Logo([int]$size) {
    # Se dibuja ocho veces más grande y se reduce: los bordes quedan limpios en los tamaños pequeños.
    $big = New-Object Drawing.Bitmap ($size * 8), ($size * 8), ([Drawing.Imaging.PixelFormat]::Format32bppPArgb)
    $g = [Drawing.Graphics]::FromImage($big)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.ScaleTransform($size * 8 / 256, $size * 8 / 256)

    # Por debajo de 32 píxeles, el cuadro llega al borde y los rayos son más gruesos: si no, se ven borrosos.
    if ($size -lt 32) {
        $margin = 0
        $play = (56, 72), (138, 128), (56, 184); $round = 24; $width = 22
        $rays = @(172, 82, 194, 62), @(188, 128, 214, 128), @(172, 174, 194, 194)
    } else {
        $margin = 8
        $play = (62, 74), (142, 128), (62, 182); $round = 20; $width = 16
        $rays = @(168, 84, 192, 64), @(180, 128, 210, 128), @(168, 172, 192, 192)
    }
    $tile = New-Object Drawing.Drawing2D.GraphicsPath
    $far = 256 - $margin - 120
    foreach ($corner in @($margin, $margin, 180), @($far, $margin, 270), @($far, $far, 0), @($margin, $far, 90)) {
        $tile.AddArc($corner[0], $corner[1], 120, 120, $corner[2], 90)
    }
    $tile.CloseFigure()
    $g.FillPath((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(14, 106, 117))), $tile)

    $white = [Drawing.Color]::FromArgb(242, 251, 249)
    $points = [Drawing.PointF[]]($play | ForEach-Object { New-Object Drawing.PointF $_[0], $_[1] })
    $edge = New-Object Drawing.Pen $white, $round
    $edge.LineJoin = 'Round'
    $g.FillPolygon((New-Object Drawing.SolidBrush $white), $points)
    $g.DrawPolygon($edge, $points)
    $light = New-Object Drawing.Pen ([Drawing.Color]::FromArgb(127, 230, 210)), $width
    $light.StartCap = $light.EndCap = 'Round'
    foreach ($ray in $rays) { $g.DrawLine($light, $ray[0], $ray[1], $ray[2], $ray[3]) }
    $g.Dispose()

    $small = New-Object Drawing.Bitmap $size, $size, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($small)
    $g.InterpolationMode = 'HighQualityBicubic'
    $g.PixelOffsetMode = 'HighQuality'
    $attributes = New-Object Drawing.Imaging.ImageAttributes
    $attributes.SetWrapMode('TileFlipXY')
    $all = New-Object Drawing.Rectangle 0, 0, $size, $size
    $g.DrawImage($big, $all, 0, 0, $big.Width, $big.Height, 'Pixel', $attributes)
    $g.Dispose()
    $big.Dispose()
    $png = New-Object IO.MemoryStream
    $small.Save($png, [Drawing.Imaging.ImageFormat]::Png)
    $small.Dispose()
    , $png.ToArray()
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = @{}
foreach ($size in $sizes) { $images[$size] = New-Logo $size }
[IO.File]::WriteAllBytes("$assets\icon.png", $images[256])

$ico = New-Object IO.BinaryWriter ([IO.File]::Create("$assets\icon.ico"))
$ico.Write([uint16]0); $ico.Write([uint16]1); $ico.Write([uint16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
foreach ($size in $sizes) {
    # En este formato, 256 se escribe como 0.
    $ico.Write([byte]($size % 256)); $ico.Write([byte]($size % 256)); $ico.Write([uint16]0)
    $ico.Write([uint16]1); $ico.Write([uint16]32)
    $ico.Write([uint32]$images[$size].Length); $ico.Write([uint32]$offset)
    $offset += $images[$size].Length
}
foreach ($size in $sizes) { $ico.Write([byte[]]$images[$size]) }
$ico.Dispose()
"Listos: assets\icon.png y assets\icon.ico"
