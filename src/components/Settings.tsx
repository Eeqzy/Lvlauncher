import { useState } from 'react';

function Settings() {
  const [settings, setSettings] = useState({
    theme: 'dark',
    accent: 'warm',
    ram: 8192,
    javaPath: 'C:\\Program Files\\Java\\jdk-21\\bin\\java.exe',
    gameDirectory: 'C:\\Users\\User\\AppData\\Roaming\\.minecraft'
  });
  
  const [isSaving, setIsSaving] = useState(false);
  
  const handleSave = () => {
    setIsSaving(true);
    // Здесь будет логика сохранения настроек
    setTimeout(() => {
      setIsSaving(false);
      alert('Настройки сохранены!');
    }, 1000);
  };
  
  return (
    <div className="flex min-h-dvh">
      <main className="flex-1 p-4">
        <h1 className="text-2xl font-bold mb-4">Настройки</h1>
        
        <div className="border border-divider rounded-lg bg-frame p-4 mb-4">
          <h2 className="font-bold mb-3">Внешний вид</h2>
          
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4 mb-4">
            <div>
              <label className="block text-sm font-medium mb-1">Тема</label>
              <select
                className="w-full rounded-lg border border-edge bg-frame px-3 py-2 text-ink focus:outline-none focus:ring-2 focus:ring-accent"
                value={settings.theme}
                onChange={(e) => setSettings({...settings, theme: e.target.value})}
              >
                <option value="light">Светлая</option>
                <option value="dark">Темная</option>
              </select>
            </div>
            
            <div>
              <label className="block text-sm font-medium mb-1">Цветовая схема</label>
              <select
                className="w-full rounded-lg border border-edge bg-frame px-3 py-2 text-ink focus:outline-none focus:ring-2 focus:ring-accent"
                value={settings.accent}
                onChange={(e) => setSettings({...settings, accent: e.target.value})}
              >
                <option value="warm">Теплый</option>
                <option value="cool">Холодный</option>
                <option value="green">Зеленый</option>
              </select>
            </div>
          </div>
        </div>
        
        <div className="border border-divider rounded-lg bg-frame p-4 mb-4">
          <h2 className="font-bold mb-3">Системные настройки</h2>
          
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4 mb-4">
            <div>
              <label className="block text-sm font-medium mb-1">ОЗУ (МБ)</label>
              <input
                type="number"
                className="w-full rounded-lg border border-edge bg-frame px-3 py-2 text-ink focus:outline-none focus:ring-2 focus:ring-accent"
                value={settings.ram}
                onChange={(e) => setSettings({...settings, ram: parseInt(e.target.value) || 0})}
              />
            </div>
          </div>
          
          <div className="mb-4">
            <label className="block text-sm font-medium mb-1">Путь к Java</label>
            <div className="flex gap-2">
              <input
                type="text"
                className="flex-1 rounded-lg border border-edge bg-frame px-3 py-2 text-ink focus:outline-none focus:ring-2 focus:ring-accent"
                value={settings.javaPath}
                onChange={(e) => setSettings({...settings, javaPath: e.target.value})}
              />
              <button className="px-3 py-2 rounded-lg border border-edge bg-frame hover:bg-hover">
                Обзор
              </button>
            </div>
          </div>
          
          <div className="mb-4">
            <label className="block text-sm font-medium mb-1">Папка игры</label>
            <div className="flex gap-2">
              <input
                type="text"
                className="flex-1 rounded-lg border border-edge bg-frame px-3 py-2 text-ink focus:outline-none focus:ring-2 focus:ring-accent"
                value={settings.gameDirectory}
                onChange={(e) => setSettings({...settings, gameDirectory: e.target.value})}
              />
              <button className="px-3 py-2 rounded-lg border border-edge bg-frame hover:bg-hover">
                Обзор
              </button>
            </div>
          </div>
        </div>
        
        <div className="flex justify-end">
          <button
            onClick={handleSave}
            disabled={isSaving}
            className="px-4 py-2 rounded-lg bg-accent text-white hover:bg-accent/90 disabled:opacity-50"
          >
            {isSaving ? 'Сохранение...' : 'Сохранить настройки'}
          </button>
        </div>
      </main>
    </div>
  );
}

export default Settings;