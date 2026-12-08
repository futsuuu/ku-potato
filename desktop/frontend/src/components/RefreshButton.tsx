import RotateCw from "@lucide/solid/icons/rotate-cw";

export default function RefreshButton(props: {
  label: string;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <button
      class="refresh-button"
      aria-label={props.label}
      title={props.label}
      disabled={props.disabled}
      onClick={() => props.onClick()}
    >
      <RotateCw class="icon" aria-hidden="true" />
    </button>
  );
}
