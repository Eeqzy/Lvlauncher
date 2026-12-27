import { useState, useEffect, useRef } from 'react';

interface LogEntry {
  time: string;
  level: 'INFO' | 'WARN' | 'ERROR';
  message: string;
}

interface DebugConsoleProps {
  logs: LogEntry[];
  clear: () => void;
}

export function DebugConsole({ logs, clear }: DebugConsoleProps) {
  const logsEndRef = useRef<HTMLDivElement>(null);
  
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
    <div className="flex flex-col h-full">
      <div className="flex justify-between items-center mb-3">
        <h4 className="font-medium">Журнал событий</h4>
        <button 
          onClick={clear}
          className="text-sm text-muted hover:text-ink"
        >
          Очистить
        </button>
      </div>
      
      <div className="flex-1 border border-divider rounded-lg bg-carbon p-3 overflow-y-auto font-mono text-sm">
        {logs.length === 0 ? (
          <p className="text-muted">Журнал пуст</p>
        ) : (
          <>
            {logs.map((log, index) => (
              <div key={index} className="flex gap-2 mb-1">
                <span className="text-muted">{log.time}</span>
                <span className={`font-medium ${getLevelColor(log.level)}`}>[{log.level}]</span>
                <span>{log.message}</span>
              </div>
            ))}
            <div ref={logsEndRef} />
          </>
        )}
      </div>
    </div>
  );
}