import { useEffect, useState } from "react";
import type { Account } from "../api/tauri";

interface PlayerAvatarProps {
  account?: Account | null;
  className?: string;
}

function SteveHeadSvg({ className }: { className: string }) {
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 8 8"
      shapeRendering="crispEdges"
      className={`${className} shrink-0 rounded-full bg-[#3f2a1d]`}
    >
      {/* Skin base */}
      <rect width="8" height="8" fill="#c69670" />
      {/* Hair */}
      <rect x="0" y="0" width="8" height="2" fill="#4a3121" />
      <rect x="0" y="2" width="1" height="1" fill="#4a3121" />
      <rect x="7" y="2" width="1" height="1" fill="#4a3121" />
      {/* Subtle shading on forehead/cheeks */}
      <rect x="1" y="2" width="6" height="1" fill="#b98660" />
      {/* Eyes */}
      <rect x="1" y="4" width="1" height="1" fill="#ffffff" />
      <rect x="2" y="4" width="1" height="1" fill="#493b78" />
      <rect x="5" y="4" width="1" height="1" fill="#493b78" />
      <rect x="6" y="4" width="1" height="1" fill="#ffffff" />
      {/* Nose */}
      <rect x="3" y="5" width="2" height="1" fill="#9a684a" />
      {/* Mouth / Beard */}
      <rect x="2" y="6" width="1" height="1" fill="#6b4028" />
      <rect x="3" y="6" width="2" height="1" fill="#8b5539" />
      <rect x="5" y="6" width="1" height="1" fill="#6b4028" />
      <rect x="2" y="7" width="4" height="1" fill="#6b4028" />
    </svg>
  );
}

function getAvatarUrls(uuid: string): string[] {
  const clean = uuid.replace(/-/g, "").toLowerCase();
  if (!clean) return [];
  return [
    `https://minotar.net/avatar/${clean}/64.png`,
    `https://mc-heads.net/avatar/${clean}/64`,
  ];
}

export function PlayerAvatar({ account, className = "size-7" }: PlayerAvatarProps) {
  const isMs = account?.account_type === "microsoft" && !!account.uuid;
  const [sourceIndex, setSourceIndex] = useState(0);

  useEffect(() => {
    setSourceIndex(0);
  }, [isMs, account?.uuid]);

  if (!isMs || !account?.uuid) {
    return <SteveHeadSvg className={className} />;
  }

  const urls = getAvatarUrls(account.uuid);
  if (sourceIndex >= urls.length) {
    return <SteveHeadSvg className={className} />;
  }

  return (
    <img
      aria-hidden="true"
      alt=""
      src={urls[sourceIndex]}
      onError={() => setSourceIndex((prev) => prev + 1)}
      className={`${className} shrink-0 rounded-full bg-hover object-cover`}
      loading="lazy"
      style={{ imageRendering: "pixelated" }}
    />
  );
}
