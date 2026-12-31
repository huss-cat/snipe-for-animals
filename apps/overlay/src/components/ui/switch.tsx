import { Switch as SwitchPrimitive } from "@base-ui/react/switch";

export function Switch(props: Omit<SwitchPrimitive.Root.Props, "className">) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      className="group/switch relative inline-flex h-6 w-10 shrink-0 cursor-pointer items-center rounded-full bg-input p-[3px] outline-none transition-[background-color] duration-150 after:absolute after:-inset-x-3 after:-inset-y-2.5 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring data-checked:bg-primary"
      {...props}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        className="block size-[18px] rounded-full bg-foreground shadow-sm transition-[translate,scale,background-color] duration-160 ease-out group-active/switch:scale-90 data-checked:translate-x-4 data-checked:bg-primary-foreground motion-reduce:transition-[background-color] motion-reduce:group-active/switch:scale-100"
      />
    </SwitchPrimitive.Root>
  );
}
