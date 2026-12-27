import { useState } from 'react';

function Home() {
  const [theme, setTheme] = useState<'light' | 'dark'>('dark');
  
  return (
    <div className="flex min-h-dvh">
      <main className="flex-1 p-4">
        <h1 className="text-2xl font-bold mb-4">Добро пожаловать в LVLauncher</h1>
        <p className="text-muted mb-4">Это прототип десктопного лаунчера Minecraft на базе Tauri v2</p>
        
        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          <div className="border border-divider rounded-lg p-4 bg-frame">
            <h2 className="font-bold mb-2">Сборки</h2>
            <p className="text-sm text-muted">Управление сборками Minecraft</p>
          </div>
          
          <div className="border border-divider rounded-lg p-4 bg-frame">
            <h2 className="font-bold mb-2">Моды</h2>
            <p className="text-sm text-muted">Установка и управление модами</p>
          </div>
          
          <div className="border border-divider rounded-lg p-4 bg-frame">
            <h2 className="font-bold mb-2">Настройки</h2>
            <p className="text-sm text-muted">Конфигурация лаунчера</p>
          </div>
        </div>
      </main>
    </div>
  );
}

export default Home;