# Genera en samples/ un archivo corto por cada combinación de códecs que comprueba tests/codecs.rs.
# Uso: scripts\make-samples.ps1 -Ffmpeg C:\ruta\ffmpeg.exe
param([string]$Ffmpeg = 'ffmpeg')
$ErrorActionPreference = 'Stop'
$out = Join-Path $PSScriptRoot '..\samples'
New-Item -ItemType Directory -Force $out | Out-Null

$v = '-f lavfi -i testsrc2=size=640x360:rate=25:duration=5'
$a = '-f lavfi -i sine=frequency=440:sample_rate=48000:duration=5'
$x264 = '-c:v libx264 -pix_fmt yuv420p'
$hdr = '-c:v libx265 -pix_fmt yuv420p10le -color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc -x265-params log-level=error:hdr10=1:repeat-headers=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc'
$samples = [ordered]@{
    'h264_aac.mp4'          = "$v $a $x264 -c:a aac"
    'h264_10bit_flac.mkv'   = "$v $a -c:v libx264 -pix_fmt yuv420p10le -c:a flac"
    'hevc_eac3.mp4'         = "$v $a -c:v libx265 -x265-params log-level=error -pix_fmt yuv420p -tag:v hvc1 -c:a eac3"
    'hevc_hdr10_truehd.mkv' = "$v $a $hdr -c:a truehd -strict -2"
    'av1_opus.webm'         = "$v $a -c:v libsvtav1 -pix_fmt yuv420p -c:a libopus"
    'vp8_vorbis.webm'       = "$v $a -c:v libvpx -b:v 1M -pix_fmt yuv420p -c:a libvorbis"
    'vp9_opus.webm'         = "$v $a -c:v libvpx-vp9 -b:v 1M -pix_fmt yuv420p -c:a libopus"
    'mpeg2_ac3.ts'          = "$v $a -c:v mpeg2video -b:v 3M -pix_fmt yuv420p -c:a ac3"
    'mpeg2_mp2.mpg'         = "$v $a -c:v mpeg2video -b:v 3M -pix_fmt yuv420p -c:a mp2"
    'xvid_mp3.avi'          = "$v $a -c:v mpeg4 -vtag xvid -b:v 2M -pix_fmt yuv420p -c:a libmp3lame"
    'wmv2_wma.wmv'          = "$v $a -c:v wmv2 -b:v 2M -pix_fmt yuv420p -c:a wmav2"
    'prores_pcm.mov'        = "$v $a -c:v prores_ks -pix_fmt yuv422p10le -c:a pcm_s24le"
    'mjpeg_pcm.avi'         = "$v $a -c:v mjpeg -pix_fmt yuvj420p -c:a pcm_s16le"
    'flv1_mp3.flv'          = "$v $a -c:v flv -b:v 2M -pix_fmt yuv420p -ar 44100 -c:a libmp3lame"
    'h264_dts.mkv'          = "$v $a $x264 -c:a dca -strict -2"
    'alac.m4a'              = "$a -c:a alac"
    'mp3.mp3'               = "$a -c:a libmp3lame"
    'flac.flac'             = "$a -c:a flac"
    'vorbis.ogg'            = "$a -c:a libvorbis"
    'wav.wav'               = "$a -c:a pcm_s16le"
}
function Invoke-Ffmpeg([string]$arguments, [string]$file) {
    & $Ffmpeg (('-y -hide_banner -loglevel error ' + $arguments).Split(' ') + (Join-Path $out $file))
    if ($LASTEXITCODE -ne 0) { throw "ffmpeg ha fallado con $file" }
    Write-Output "OK $file"
}
# Dura lo bastante como para que el reproductor recuerde la posición.
$samples['largo.mp4'] = '-f lavfi -i testsrc2=size=320x180:rate=25:duration=90 -f lavfi -i sine=frequency=440:sample_rate=48000:duration=90 -c:v libx264 -pix_fmt yuv420p -c:a aac'
foreach ($s in $samples.GetEnumerator()) { Invoke-Ffmpeg $s.Value $s.Key }

# Vídeo con dos pistas de audio, dos de subtítulos y capítulos.
$utf8 = New-Object System.Text.UTF8Encoding $false
$srt = "1`n00:00:00,500 --> 00:00:04,500`n{0}`n"
[IO.File]::WriteAllText("$out\es.srt", ($srt -f ([string][char]0xA1 + 'Hola desde los subt' + [char]0xED + 'tulos!')), $utf8)
[IO.File]::WriteAllText("$out\en.srt", ($srt -f 'Hello from the subtitles!'), $utf8)
[IO.File]::WriteAllText("$out\capitulos.txt", ";FFMETADATA1`n[CHAPTER]`nTIMEBASE=1/1`nSTART=0`nEND=2`ntitle=Inicio`n[CHAPTER]`nTIMEBASE=1/1`nSTART=2`nEND=5`ntitle=Final`n", $utf8)
$b = '-f lavfi -i sine=frequency=660:sample_rate=48000:duration=5'
Push-Location $out
try {
    Invoke-Ffmpeg ("$v $a $b -i es.srt -i en.srt -i capitulos.txt -map 0 -map 1 -map 2 -map 3 -map 4 -map_chapters 5 $x264 " +
        '-c:a:0 aac -c:a:1 ac3 -c:s:0 srt -c:s:1 ass -metadata:s:a:0 language=spa -metadata:s:a:1 language=eng ' +
        '-metadata:s:s:0 language=spa -metadata:s:s:1 language=eng -disposition:s:0 default') 'pistas.mkv'
} finally {
    Pop-Location
    Remove-Item "$out\es.srt", "$out\en.srt", "$out\capitulos.txt"
}
