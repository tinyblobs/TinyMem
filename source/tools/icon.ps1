# Makes res\app.ico out of the way he draws himself:  icon.ps1 path\to\a\test\build.exe
# The test build draws him big, on black and on white. The difference tells how see-through each pixel is.
# In the sizes for the taskbar he has a bigger face and bigger chips. Few colours keep the file small.
param([Parameter(Mandatory)][string]$exe, [string]$out = "$PSScriptRoot\..\res\app.ico")
$ErrorActionPreference = 'Stop'
$sizes = @(16, 'j', 48), @(20, 'j', 56), @(24, 'j', 64), @(32, 'i', 80), @(48, 'i', 96) # size, drawing, colours

Add-Type -ReferencedAssemblies System.Drawing @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.IO.Compression;
using System.Runtime.InteropServices;
using System.Text;

public static class TinyIcon {
    const int Big = 1560;

    static int[] Read(Bitmap b, int left) {
        var d = b.LockBits(new Rectangle(left, 0, Big, Big), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        var a = new int[Big * Big];
        for (int y = 0; y < Big; y++) Marshal.Copy(d.Scan0 + y * d.Stride, a, y * Big, Big);
        b.UnlockBits(d);
        return a;
    }
    static double Light(double v) { return Math.Pow((int)Math.Min(255, v) / 255.0, 2.2); }
    static int Back(double v) { return (int)Math.Round(Math.Pow(v, 1 / 2.2) * 255); }

    /// Shrinks him by averaging blocks of pixels, in linear light, and packs him as a PNG.
    public static byte[] Make(string file, int n, int colours) {
        int[] black, white;
        using (var b = new Bitmap(file)) { black = Read(b, 0); white = Read(b, Big); }
        var px = new int[n * n];
        double f = (double)Big / n;
        for (int i = 0; i < n * n; i++) {
            int x = i % n, y = i / n, count = 0;
            double red = 0, green = 0, blue = 0, all = 0;
            for (int yy = (int)(y * f); yy < (int)((y + 1) * f); yy++)
                for (int xx = (int)(x * f); xx < (int)((x + 1) * f); xx++) {
                    count++;
                    int p = black[yy * Big + xx], q = white[yy * Big + xx];
                    double a = Math.Min(1, 1 - ((q >> 8 & 255) - (p >> 8 & 255)) / 255.0);
                    if (a <= 0.004) continue;
                    all += a;
                    red += a * Light((p >> 16 & 255) / a);
                    green += a * Light((p >> 8 & 255) / a);
                    blue += a * Light((p & 255) / a);
                }
            if (all > 0)
                px[i] = (int)Math.Round(all / count * 255) << 24 | Back(red / all) << 16 | Back(green / all) << 8 | Back(blue / all);
        }
        Reduce(px, colours);
        return Png(px, n);
    }

    static double Distance(double[] a, double[] b) {
        double s = 0;
        for (int i = 0; i < 4; i++) s += (a[i] - b[i]) * (a[i] - b[i]);
        return s;
    }
    /// Gives every pixel the best of a few colours (k-means, the eye's favourite green counts more).
    static void Reduce(int[] px, int count) {
        int len = px.Length;
        var v = new double[len][];
        for (int i = 0; i < len; i++) {
            double a = px[i] >> 24 & 255;
            v[i] = new double[] { a, (px[i] >> 16 & 255) * a / 255, (px[i] >> 8 & 255) * a / 255 * 1.3, (px[i] & 255) * a / 255 * 0.8 };
        }
        // Starts with nothing at all, and then always the colour that is furthest from those it has.
        var c = new List<double[]> { new double[4] };
        var far = new double[len];
        for (int i = 0; i < len; i++) far[i] = Distance(v[i], c[0]);
        while (c.Count < count) {
            int most = 0;
            for (int i = 1; i < len; i++) if (far[i] > far[most]) most = i;
            if (far[most] < 1) break;
            c.Add((double[])v[most].Clone());
            for (int i = 0; i < len; i++) far[i] = Math.Min(far[i], Distance(v[i], c[c.Count - 1]));
        }
        var to = new int[len];
        for (int round = 0; round < 40; round++) {
            var sum = new double[c.Count][];
            var members = new int[c.Count];
            for (int j = 0; j < c.Count; j++) sum[j] = new double[4];
            for (int i = 0; i < len; i++) {
                double least = double.MaxValue;
                for (int j = 0; j < c.Count; j++) {
                    double d = Distance(v[i], c[j]);
                    if (d < least) { least = d; to[i] = j; }
                }
                members[to[i]]++;
                for (int e = 0; e < 4; e++) sum[to[i]][e] += v[i][e];
            }
            for (int j = 1; j < c.Count; j++)
                if (members[j] > 0) for (int e = 0; e < 4; e++) c[j][e] = sum[j][e] / members[j];
        }
        for (int i = 0; i < len; i++) {
            var k = c[to[i]];
            int a = (int)Math.Round(k[0]);
            Func<double, int> full = x => Math.Max(0, Math.Min(255, (int)Math.Round(x * 255 / k[0])));
            px[i] = a < 4 ? 0 : a << 24 | full(k[1]) << 16 | full(k[2] / 1.3) << 8 | full(k[3] / 0.8);
        }
    }

    /// The smallest of six PNGs: each line filter on its own, and the best one line by line.
    static byte[] Png(int[] px, int n) {
        byte[] best = null;
        for (int mode = 0; mode < 6; mode++) {
            var raw = new MemoryStream();
            var old = new byte[n * 4];
            for (int y = 0; y < n; y++) {
                var line = new byte[n * 4];
                for (int x = 0; x < n; x++) {
                    int q = px[y * n + x];
                    line[x * 4] = (byte)(q >> 16);
                    line[x * 4 + 1] = (byte)(q >> 8);
                    line[x * 4 + 2] = (byte)q;
                    line[x * 4 + 3] = (byte)(q >> 24);
                }
                byte[] pick = null;
                int kind = 0;
                long least = long.MaxValue;
                for (int filter = 0; filter < 5; filter++) {
                    if (mode < 5 && filter != mode) continue;
                    var o = new byte[n * 4];
                    long size = 0;
                    for (int i = 0; i < n * 4; i++) {
                        o[i] = (byte)(line[i] - Guess(filter, i >= 4 ? line[i - 4] : 0, old[i], i >= 4 ? old[i - 4] : 0));
                        size += Math.Min(o[i], 256 - o[i]);
                    }
                    if (size < least) { least = size; pick = o; kind = filter; }
                }
                raw.WriteByte((byte)kind);
                raw.Write(pick, 0, pick.Length);
                old = line;
            }
            var file = Pack(raw.ToArray(), n);
            if (best == null || file.Length < best.Length) best = file;
        }
        return best;
    }
    static int Guess(int filter, int left, int up, int corner) {
        if (filter < 4) return filter == 0 ? 0 : filter == 1 ? left : filter == 2 ? up : (left + up) / 2;
        int e = left + up - corner, a = Math.Abs(e - left), b = Math.Abs(e - up), c = Math.Abs(e - corner);
        return a <= b && a <= c ? left : b <= c ? up : corner;
    }
    static byte[] Pack(byte[] raw, int n) {
        var data = new MemoryStream();
        data.WriteByte(0x78);
        data.WriteByte(0xDA);
        using (var z = new DeflateStream(data, CompressionLevel.Optimal, true)) z.Write(raw, 0, raw.Length);
        uint s1 = 1, s2 = 0;
        foreach (byte b in raw) { s1 = (s1 + b) % 65521; s2 = (s2 + s1) % 65521; }
        data.Write(Number(s2 << 16 | s1), 0, 4);
        var head = new MemoryStream();
        head.Write(Number((uint)n), 0, 4);
        head.Write(Number((uint)n), 0, 4);
        head.Write(new byte[] { 8, 6, 0, 0, 0 }, 0, 5); // 8 bits each of red, green, blue and alpha
        var m = new MemoryStream();
        m.Write(new byte[] { 0x89, 0x50, 0x4E, 0x47, 13, 10, 26, 10 }, 0, 8);
        Chunk(m, "IHDR", head.ToArray());
        Chunk(m, "IDAT", data.ToArray());
        Chunk(m, "IEND", new byte[0]);
        return m.ToArray();
    }
    static byte[] Number(uint v) { return new byte[] { (byte)(v >> 24), (byte)(v >> 16), (byte)(v >> 8), (byte)v }; }
    static void Chunk(Stream m, string name, byte[] data) {
        var all = new byte[data.Length + 4];
        Encoding.ASCII.GetBytes(name, 0, 4, all, 0);
        data.CopyTo(all, 4);
        uint crc = 0xffffffff;
        foreach (byte b in all) {
            crc ^= b;
            for (int k = 0; k < 8; k++) crc = (crc & 1) != 0 ? crc >> 1 ^ 0xEDB88320 : crc >> 1;
        }
        m.Write(Number((uint)data.Length), 0, 4);
        m.Write(all, 0, all.Length);
        m.Write(Number(~crc), 0, 4);
    }
}
'@

$images = foreach ($s in $sizes) {
    $bmp = Join-Path ([IO.Path]::GetTempPath()) "TinyMem icon $($s[1]).bmp"
    $si = New-Object Diagnostics.ProcessStartInfo (Resolve-Path $exe).Path
    $si.UseShellExecute = $false
    $si.EnvironmentVariables['TM_QUIET'] = '1'
    $si.EnvironmentVariables['TM_SCRIPT'] = "$($s[1])1560"
    $si.EnvironmentVariables['TM_FILE'] = $bmp
    [Diagnostics.Process]::Start($si).WaitForExit()
    , [TinyIcon]::Make($bmp, $s[0], $s[2])
    Remove-Item $bmp
}
$file = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $file
foreach ($n in 0, 1, $sizes.Count) { $w.Write([uint16]$n) }
$at = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $n = $sizes[$i][0]
    foreach ($b in $n, $n, 0, 0) { $w.Write([byte]$b) }
    foreach ($v in 1, 32) { $w.Write([uint16]$v) }
    foreach ($v in $images[$i].Length, $at) { $w.Write([uint32]$v) }
    $at += $images[$i].Length
}
foreach ($image in $images) { $w.Write([byte[]]$image) }
[IO.File]::WriteAllBytes($out, $file.ToArray())
"$out is $($file.Length) bytes"
