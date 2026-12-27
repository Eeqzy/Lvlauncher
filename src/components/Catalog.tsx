import { useState } from 'react';

function Catalog() {
  const [mods, setMods] = useState([
    { id: 1, name: 'OptiFine', version: '1.21.3', downloads: '10M', source: 'Modrinth' },
    { id: 2, name: 'Sodium', version: '0.6.0', downloads: '5M', source: 'CurseForge' },
    { id: 3, name: 'Lithium', version: '0.12.3', downloads: '3M', source: 'Modrinth' }
  ]);
  
  const [searchTerm, setSearchTerm] = useState('');
  
  const filteredMods = mods.filter(mod => 
    mod.name.toLowerCase().includes(searchTerm.toLowerCase())
  );
  
  return (
    <div className="flex min-h-dvh">
      <main className="flex-1 p-4">
        <h1 className="text-2xl font-bold mb-4">Каталог модов</h1>
        
        <div className="mb-4">
          <input
            type="text"
            placeholder="Поиск модов..."
            className="w-full rounded-lg border border-edge bg-frame px-3 py-2 text-ink placeholder:text-muted focus:outline-none focus:ring-2 focus:ring-accent"
            value={searchTerm}
            onChange={(e) => setSearchTerm(e.target.value)}
          />
        </div>
        
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
          {filteredMods.map(mod => (
            <div key={mod.id} className="border border-divider rounded-lg bg-frame p-4">
              <h3 className="font-bold">{mod.name}</h3>
              <p className="text-sm text-muted mb-2">Версия: {mod.version}</p>
              <div className="flex justify-between items-center">
                <span className="text-xs text-muted">{mod.downloads} загрузок</span>
                <span className="text-xs bg-accent/10 px-2 py-1 rounded text-warm">{mod.source}</span>
              </div>
            </div>
          ))}
        </div>
      </main>
    </div>
  );
}

export default Catalog;