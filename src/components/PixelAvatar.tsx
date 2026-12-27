import { useState } from 'react';

interface PixelAvatarProps {
  name: string;
  size?: number;
}

export function PixelAvatar({ name, size = 32 }: PixelAvatarProps) {
  // Генерируем цвет на основе имени
  const getColor = () => {
    let hash = 0;
    for (let i = 0; i < name.length; i++) {
      hash = name.charCodeAt(i) + ((hash << 5) - hash);
    }
    const color = Math.abs(hash) % 16777215;
    return `#${color.toString(16).padStart(6, '0')}`;
  };

  const bgColor = getColor();
  
  return (
    <div 
      className="grid place-items-center rounded-lg border border-edge"
      style={{ width: size, height: size, backgroundColor: bgColor }}
    >
      <span className="text-xs font-bold text-white">
        {name.charAt(0).toUpperCase()}
      </span>
    </div>
  );
}