import { useState, useEffect, useRef } from 'react';

interface ModalProps {
  title: string;
  close: () => void;
  children: React.ReactNode;
  consoleMode?: boolean;
}

export function Modal({ title, close, children, consoleMode = false }: ModalProps) {
  const modalRef = useRef<HTMLDivElement>(null);
  
  useEffect(() => {
    const handleClickOutside = (event: MouseEvent) => {
      if (modalRef.current && !modalRef.current.contains(event.target as Node)) {
        close();
      }
    };
    
    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, [close]);
  
  useEffect(() => {
    // Закрываем модальное окно при нажатии Escape
    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        close();
      }
    };
    
    document.addEventListener('keydown', handleEscape);
    return () => document.removeEventListener('keydown', handleEscape);
  }, [close]);
  
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4">
      <div 
        ref={modalRef}
        className={`relative rounded-xl border border-divider bg-frame max-w-2xl w-full max-h-[90vh] overflow-hidden ${consoleMode ? 'h-[70vh]' : ''}`}
      >
        <div className="flex items-center justify-between p-4 border-b border-divider">
          <h3 className="font-bold">{title}</h3>
          <button 
            onClick={close}
            className="grid size-6 place-items-center rounded-md border border-edge bg-frame text-muted hover:bg-hover hover:text-ink"
            aria-label="Закрыть"
          >
            <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor" className="w-4 h-4">
              <path d="M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z"/>
            </svg>
          </button>
        </div>
        <div className={`p-4 ${consoleMode ? 'h-full overflow-y-auto' : ''}`}>
          {children}
        </div>
      </div>
    </div>
  );
}