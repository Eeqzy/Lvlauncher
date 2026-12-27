import { useState, useEffect, useRef } from 'react';

function Console() {
  const [logs, setLogs] = useState([
    { id: 1, time: '12:00:01', level: 'INFO', message: 'Запуск LVLauncher' },
    { id: 2, time: '12:00:02', level: 'INFO', message: 'Инициализация Minecraft' },
    { id: 3, time: '12:00:03', level: 'WARN', message: 'Найдены несовместимые моды' },
    { id: 4, time: '12:00:04', level: 'ERROR', message: 'Ошибка загрузки библиотеки' }
  ]);
  
  const [input, setInput] = useState('');
  const logsEndRef = useRef<HTMLDivElement>(null);
  
  const addLog = (message: string) => {
    const newLog = {
      id: Date.now(),
      time: new Date().toLocaleTimeString('ru-RU', { hour: '2-digit', minute: '2-digit', second: '2-digit' }),
      level: 'INFO',
      message
    };
    setLogs(prev => [...prev, newLog]);
  };
  
  const handleSend = (e: React.FormEvent) => {
    e.preventDefault();
    if (input.trim()) {
      addLog(`Команда: ${input}`);
      setInput('');
    }
  };
  
  useEffect(() => {
    logsEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [logs]);
  
  const getLevelColor = (level: string) => {
    switch (level) {
      case 'ERROR': return 'text-red-400';
      case 'WARN': return 'text-yellow-400';
      case 'INFO': return 'text-blue-400';
      default: return 'text-gray-400';
    }
  };
  
  return (
    <div className="flex min-h-dvh">
      <main className="flex-1 p-4 flex flex-col">
        <h1 className="text-2xl font-bold mb-4">Консоль</h1>
        
        <div className="flex-1 border border-divider rounded-lg bg-frame p-4 mb-4 overflow-y-auto">
          <div className="font-mono text-sm space-y-1">
            {logs.map(log => (
              <div key={log.id} className="flex gap-2">
                <span className="text-muted">{log.time}</span>
                <span className={`font-medium ${getLevelColor(log.level)}`}>[{log.level}]</span>
                <span>{log.message}</span>
              </div>
            ))}
            <div ref={logsEndRef} />
          </div>
        </div>
        
        <form onSubmit={handleSend} className="flex gap-2">
          <input
            type="text"
            className="flex-1 rounded-lg border border-edge bg-frame px-3 py-2 text-ink focus:outline-none focus:ring-2 focus:ring-accent"
            placeholder="Введите команду..."
            value={input}
            onChange={(e) => setInput(e.target.value)}
          />
          <button
            type="submit"
            className="px-4 py-2 rounded-lg bg-accent text-white hover:bg-accent/90"
          >
            Отправить
          </button>
        </form>
      </main>
    </div>
  );
}

export default Console;