import { useState, useEffect } from 'react';
import type { BackendAccount } from '../api/tauri';

interface PlayerAvatarProps {
  account?: BackendAccount | null;
  className?: string;
}

const STEVE_AVATAR = "data:image/svg+xml;utf8," + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8" shape-rendering="crispEdges"><path fill="#6a4938" d="M0 0h8v8H0z"/><path fill="#c69670" d="M1 2h6v6H1z"/><path fill="#8f5d45" d="M1 6h6v2H1z"/><path fill="#4c342c" d="M0 0h8v2H0zM0 2h2v1H0zM6 2h2v1H6z"/><path fill="#e6d3b8" d="M1 4h2v1H1zM5 4h2v1H5z"/><path fill="#514466" d="M2 4h1v1H2zM5 4h1v1H5z"/><path fill="#583b32" d="M3 6h2v1H3z"/></svg>`);

function skinUrl(uuid: string, size = 64): string {
  const clean = uuid.replace(/-/g, "").toLowerCase();
  return `https://mc-heads.net/avatar/${clean}/${size}`;
}

export function PlayerAvatar({ account, className = "size-7" }: PlayerAvatarProps) {
  const isMs = account?.account_type === "microsoft" && !!account.uuid;
  
  // Default to STEVE avatar for offline accounts or when no UUID
  const [src, setSrc] = useState(isMs ? skinUrl(account!.uuid) : STEVE_AVATAR);
  
  useEffect(() => {
    if (isMs && account?.uuid) {
      setSrc(skinUrl(account.uuid));
    } else {
      setSrc(STEVE_AVATAR);
    }
  }, [isMs, account?.uuid]);
  
  return (
    <img 
      aria-hidden="true" 
      alt="" 
      src={src} 
      onError={() => setSrc(STEVE_AVATAR)} 
      className={`${className} shrink-0 rounded-full bg-hover object-cover`} 
      loading="lazy"
      style={{ imageRendering: 'pixelated' }}
    />
  );
}