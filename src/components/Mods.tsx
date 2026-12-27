import { useState } from 'react';

function Mods() {
  const [mods, setMods] = useState([
    { id: 1, name: 'OptiFine', version: '1.21.3', enabled: true },
    { id: 2, name: 'Sodium', version: '0.6.0', enabled: true },
    { id: 3, name: 'Lithium', version: '0.12.3', enabled: false }
  ]);
  
  const toggleMod = (id: number) => {
    setMods(mods.map(mod => 
      mod.id === id ? { ...mod, enabled: !mod.enabled } : mod
    ));
  };
  
  return (
    <div className="flex min-h-dvh">
      <main className="flex-1 p-4">
        <h1 className="text-2xl font-bold mb-4">Моды</h1>
        
        <div className="border border-divider rounded-lg bg-frame">
          <div className="p-4 border-b border-divider">
            <h2 className="font-bold">Список модов</h2>
          </div>
          
          <div className="divide-y divide-divider">
            {mods.map(mod => (
              <div key={mod.id} className="p-4 flex items-center justify-between">
                <div>
                  <h3 className="font-medium">{mod.name}</h3>
                  <p className="text-sm text-muted">{mod.version}</p>
                </div>
                <button 
                  onClick={() => toggleMod(mod.id)}
                  className={`relative inline-flex h-6 w-11 items-center rounded-full transition-colors ${mod.enabled ? 'bg-accent' : 'bg-divider'}`}
                >
                  <span className={`inline-block h-4 w-4 transform rounded-full bg-white transition-transform ${mod.enabled ? 'translate-x-6' : 'translate-x-1'}`} />
                </button>
              </div>
            ))}
          </div>
        </div>
      </main>
    </div>
  );
}

export default Mods;