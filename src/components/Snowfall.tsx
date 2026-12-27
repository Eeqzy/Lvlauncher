import { useState, useEffect } from 'react';

export function Snowfall() {
  const [snowflakes, setSnowflakes] = useState<Array<{id: number, left: number, size: number, opacity: number, speed: number}>>([]);

  useEffect(() => {
    // Создаем снежинки
    const flakes = Array.from({ length: 50 }, (_, i) => ({
      id: i,
      left: Math.random() * 100,
      size: Math.random() * 4 + 2,
      opacity: Math.random() * 0.7 + 0.3,
      speed: Math.random() * 3 + 2
    }));
    setSnowflakes(flakes);
  }, []);

  return (
    <div className="fixed inset-0 pointer-events-none z-10">
      {snowflakes.map(flake => (
        <div
          key={flake.id}
          className="absolute rounded-full bg-white"
          style={{
            left: `${flake.left}%`,
            width: `${flake.size}px`,
            height: `${flake.size}px`,
            opacity: flake.opacity,
            animation: `fall ${flake.speed}s linear infinite`
          }}
        />
      ))}
    </div>
  );
}