$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
$dir=Join-Path $PSScriptRoot assets
function Draw-Lunavo([int]$size,[bool]$square) {
    $b=[Drawing.Bitmap]::new($size,$size)
    $g=[Drawing.Graphics]::FromImage($b)
    $g.SmoothingMode='AntiAlias'
    $g.ScaleTransform($size/1024,$size/1024)
    function Ink($hex){[Drawing.ColorTranslator]::FromHtml($hex)}
    function Shade($a,$b,$y,$h){[Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.Rectangle]::new(0,$y,1024,$h),(Ink $a),(Ink $b),80.0)}
    $bg=Shade '#35285F' '#100D24' 0 1024
    $p=[Drawing.Drawing2D.GraphicsPath]::new()
    if($square){$g.FillRectangle($bg,0,0,1024,1024)}else{
        $p.AddArc(0,0,476,476,180,90);$p.AddArc(548,0,476,476,270,90);$p.AddArc(548,548,476,476,0,90);$p.AddArc(0,548,476,476,90,90);$p.CloseFigure()
        $g.FillPath($bg,$p)
    }
    $p.Reset()
    $p.AddBezier(490,134,30,176,3,830,472,881)
    $p.AddBezier(472,881,667,904,816,766,856,621)
    $p.AddBezier(856,621,730,753,514,745,396,612)
    $p.AddBezier(396,612,282,484,300,267,490,134)
    $g.FillPath((Shade '#FFF1C5' '#FFAD55' 100 840),$p)
    $pen=[Drawing.Pen]::new((Shade '#F4EBFF' '#A88AFF' 230 440),76)
    $pen.StartCap=$pen.EndCap='Round'
    $g.DrawLine($pen,469,420,469,522)
    $g.DrawLine($pen,598,303,598,596)
    $g.DrawLine($pen,727,397,727,526)
    $g.DrawLine($pen,856,443,856,474)
    if($size -ge 32){
        $p.Reset();$p.AddBezier(788,117,801,197,815,211,895,224);$p.AddBezier(895,224,815,237,801,251,788,331);$p.AddBezier(788,331,775,251,761,237,681,224);$p.AddBezier(681,224,761,211,775,197,788,117)
        $g.FillPath([Drawing.SolidBrush]::new((Ink '#FFE1A0')),$p)
    }
    $g.Dispose();$b
}
$ico=[IO.BinaryWriter]::new([IO.File]::Create("$dir/lunavo.ico"))
$sizes=16,24,32,48,64,128,256
$ico.Write([uint16]0);$ico.Write([uint16]1);$ico.Write([uint16]$sizes.Count)
$offset=6+16*$sizes.Count
$images=foreach($n in $sizes){
    $img=Draw-Lunavo $n $false
    $s=[IO.MemoryStream]::new();$img.Save($s,[Drawing.Imaging.ImageFormat]::Png)
    if($n -eq 24){[IO.File]::WriteAllBytes("$dir/tray.png",$s.ToArray())}
    if($n -eq 128){[IO.File]::WriteAllBytes("$dir/mark.png",$s.ToArray())}
    $ico.Write([byte]($n%256));$ico.Write([byte]($n%256));$ico.Write([uint16]0);$ico.Write([uint16]1);$ico.Write([uint16]32);$ico.Write([int]$s.Length);$ico.Write([int]$offset)
    $offset+=$s.Length;$s
}
foreach($s in $images){$ico.Write($s.ToArray())};$ico.Dispose()
foreach($n in 120,180,1024){(Draw-Lunavo $n $true).Save("$dir/Icon$n.png",[Drawing.Imaging.ImageFormat]::Png)}
