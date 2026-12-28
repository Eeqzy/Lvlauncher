import { useEffect, useState } from "react";
import lv2Logo from "../assets/lv2.png";

const logoCache = new Map<string, string>();
let sourceImagePromise: Promise<HTMLImageElement> | null = null;

function loadSourceImage(): Promise<HTMLImageElement> {
  if (!sourceImagePromise) {
    sourceImagePromise = new Promise((resolve, reject) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = (err) => {
        sourceImagePromise = null;
        reject(err);
      };
      img.src = lv2Logo;
    });
  }
  return sourceImagePromise;
}

function parseHexColor(hex: string): [number, number, number] {
  const clean = hex.trim().replace(/^#/, "");
  if (/^[0-9a-f]{6}$/i.test(clean)) {
    return [
      parseInt(clean.slice(0, 2), 16),
      parseInt(clean.slice(2, 4), 16),
      parseInt(clean.slice(4, 6), 16),
    ];
  }
  return [217, 107, 39];
}

function luminance(r: number, g: number, b: number): number {
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function detectBackgroundLuminance(data: Uint8ClampedArray, width: number, height: number): number {
  const cornerPoints = [
    [0, 0],
    [width - 1, 0],
    [0, height - 1],
    [width - 1, height - 1],
  ];

  const opaqueCornerLums: number[] = [];
  for (const [x, y] of cornerPoints) {
    const idx = (y * width + x) * 4;
    if (data[idx + 3] >= 200) {
      opaqueCornerLums.push(luminance(data[idx], data[idx + 1], data[idx + 2]));
    }
  }

  if (opaqueCornerLums.length > 0) {
    return opaqueCornerLums.reduce((sum, v) => sum + v, 0) / opaqueCornerLums.length;
  }

  // Outer corners are transparent (e.g. rounded squircle icon): sample inner margin ring
  const innerPoints = [
    [Math.floor(width * 0.2), Math.floor(height * 0.2)],
    [Math.floor(width * 0.8), Math.floor(height * 0.2)],
    [Math.floor(width * 0.2), Math.floor(height * 0.8)],
    [Math.floor(width * 0.8), Math.floor(height * 0.8)],
    [Math.floor(width * 0.5), Math.floor(height * 0.12)],
    [Math.floor(width * 0.5), Math.floor(height * 0.88)],
  ];

  const innerLums: number[] = [];
  for (const [x, y] of innerPoints) {
    const idx = (y * width + x) * 4;
    if (data[idx + 3] >= 200) {
      innerLums.push(luminance(data[idx], data[idx + 1], data[idx + 2]));
    }
  }

  if (innerLums.length > 0) {
    innerLums.sort((a, b) => a - b);
    return innerLums[Math.floor(innerLums.length / 2)];
  }

  return 0;
}

function renderTintedLogo(img: HTMLImageElement, accentColor: string): string {
  const normalized = accentColor.trim().toUpperCase();
  const cached = logoCache.get(normalized);
  if (cached) return cached;

  const srcSize = 256;
  const srcCanvas = document.createElement("canvas");
  srcCanvas.width = srcSize;
  srcCanvas.height = srcSize;
  const srcCtx = srcCanvas.getContext("2d");
  if (!srcCtx) return lv2Logo;

  srcCtx.clearRect(0, 0, srcSize, srcSize);
  srcCtx.drawImage(img, 0, 0, srcSize, srcSize);

  const imageData = srcCtx.getImageData(0, 0, srcSize, srcSize);
  const { data } = imageData;
  const bgLum = detectBackgroundLuminance(data, srcSize, srcSize);
  const isDarkBg = bgLum < 128;
  const [ar, ag, ab] = parseHexColor(normalized);

  let minX = srcSize;
  let minY = srcSize;
  let maxX = -1;
  let maxY = -1;

  for (let y = 0; y < srcSize; y += 1) {
    for (let x = 0; x < srcSize; x += 1) {
      const i = (y * srcSize + x) * 4;
      const origAlpha = data[i + 3];
      if (origAlpha === 0) {
        data[i + 3] = 0;
        continue;
      }

      const lum = luminance(data[i], data[i + 1], data[i + 2]);
      let strength: number;
      if (isDarkBg) {
        const low = bgLum + 18;
        const high = Math.max(low + 1, 238);
        strength = (lum - low) / (high - low);
      } else {
        const high = bgLum - 18;
        const low = Math.min(high - 1, 18);
        strength = (high - lum) / (high - low);
      }

      if (strength <= 0) {
        data[i + 3] = 0;
      } else {
        const clamped = Math.min(1, strength);
        const outAlpha = Math.round((origAlpha / 255) * clamped * 255);
        data[i] = ar;
        data[i + 1] = ag;
        data[i + 2] = ab;
        data[i + 3] = outAlpha;

        if (outAlpha > 15) {
          if (x < minX) minX = x;
          if (y < minY) minY = y;
          if (x > maxX) maxX = x;
          if (y > maxY) maxY = y;
        }
      }
    }
  }

  srcCtx.putImageData(imageData, 0, 0);

  const outSize = 128;
  const outCanvas = document.createElement("canvas");
  outCanvas.width = outSize;
  outCanvas.height = outSize;
  const outCtx = outCanvas.getContext("2d");
  if (!outCtx) return srcCanvas.toDataURL("image/png");

  outCtx.clearRect(0, 0, outSize, outSize);
  outCtx.imageSmoothingEnabled = true;
  outCtx.imageSmoothingQuality = "high";

  if (maxX >= minX && maxY >= minY) {
    const cropW = maxX - minX + 1;
    const cropH = maxY - minY + 1;
    const scale = outSize / Math.max(cropW, cropH);
    const drawW = cropW * scale;
    const drawH = cropH * scale;
    const offsetX = (outSize - drawW) / 2;
    const offsetY = (outSize - drawH) / 2;
    outCtx.drawImage(srcCanvas, minX, minY, cropW, cropH, offsetX, offsetY, drawW, drawH);
  } else {
    outCtx.drawImage(srcCanvas, 0, 0, outSize, outSize);
  }

  const dataUrl = outCanvas.toDataURL("image/png");
  logoCache.set(normalized, dataUrl);
  return dataUrl;
}

interface AccentLogoProps {
  accentColor: string;
  className?: string;
  alt?: string;
}

export function AccentLogo({
  accentColor,
  className = "size-6",
  alt = "LVLauncher",
}: AccentLogoProps) {
  const normalized = accentColor.trim().toUpperCase();
  const [src, setSrc] = useState<string | null>(() => logoCache.get(normalized) ?? null);

  useEffect(() => {
    const cached = logoCache.get(normalized);
    if (cached) {
      setSrc(cached);
      return;
    }

    let cancelled = false;
    loadSourceImage()
      .then((img) => {
        if (cancelled) return;
        setSrc(renderTintedLogo(img, normalized));
      })
      .catch(() => {
        if (!cancelled) setSrc(null);
      });

    return () => {
      cancelled = true;
    };
  }, [normalized]);

  if (!src) {
    return (
      <span
        aria-hidden="true"
        className={`${className} inline-block shrink-0`}
      />
    );
  }

  return (
    <img
      src={src}
      alt={alt}
      draggable={false}
      className={`${className} shrink-0 select-none object-contain`}
    />
  );
}
