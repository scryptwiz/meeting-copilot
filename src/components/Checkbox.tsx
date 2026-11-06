import { Icon } from "./Icon";

type CheckboxProps = {
  checked: boolean;
  label: string;
  onChange: () => void;
};

export function Checkbox({ checked, label, onChange }: CheckboxProps) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked}
      aria-label={label}
      className={`checkbox${checked ? " is-checked" : ""}`}
      onClick={onChange}
    >
      {checked && <Icon name="check" size={12} strokeWidth={3} />}
    </button>
  );
}
