import { useState } from 'react';

interface Option {
  value: string;
  label: string;
}

interface PickerProps {
  label: string;
  value: string;
  options: Option[];
  onChange: (value: string) => void;
}

export function Picker({ label, value, options, onChange }: PickerProps) {
  return (
    <div className="space-y-1">
      <label className="block text-sm font-medium">{label}</label>
      <select
        className="w-full rounded-lg border border-edge bg-frame px-3 py-2 text-ink focus:outline-none focus:ring-2 focus:ring-accent"
        value={value}
        onChange={(e) => onChange(e.target.value)}
      >
        {options.map(option => (
          <option key={option.value} value={option.value}>
            {option.label}
          </option>
        ))}
      </select>
    </div>
  );
}