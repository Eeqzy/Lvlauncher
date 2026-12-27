import { useState } from 'react';

interface CheckboxProps {
  label: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}

export function Checkbox({ label, checked, onChange }: CheckboxProps) {
  return (
    <div className="flex items-center">
      <input
        type="checkbox"
        className="rounded border-edge bg-frame text-accent focus:ring-accent"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
      />
      <label className="ml-2 text-sm">{label}</label>
    </div>
  );
}