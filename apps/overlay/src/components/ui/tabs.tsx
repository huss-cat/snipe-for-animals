import { Tabs as TabsPrimitive } from "@base-ui/react/tabs";

export const Tabs = TabsPrimitive.Root;

export function TabsList(props: Omit<TabsPrimitive.List.Props, "className">) {
  return (
    <TabsPrimitive.List
      data-slot="tabs-list"
      className="relative grid h-10 grid-cols-2 rounded-xl bg-card p-[3px] inset-ring inset-ring-border before:absolute before:inset-y-[3px] before:left-[3px] before:w-[calc(50%-3px)] before:rounded-[9px] before:bg-secondary before:transition-[translate] before:duration-200 before:ease-out has-[>:last-child[data-active]]:before:translate-x-full motion-reduce:before:transition-none"
      {...props}
    />
  );
}

export function TabsTrigger(props: Omit<TabsPrimitive.Tab.Props, "className">) {
  return (
    <TabsPrimitive.Tab
      data-slot="tabs-trigger"
      className="relative cursor-pointer rounded-[9px] text-sm font-medium text-muted-foreground outline-none transition-[color] duration-150 hover:text-foreground focus-visible:outline-2 focus-visible:outline-ring data-active:text-foreground"
      {...props}
    />
  );
}

export function TabsContent(props: Omit<TabsPrimitive.Panel.Props, "className">) {
  return <TabsPrimitive.Panel data-slot="tabs-content" className="outline-none" {...props} />;
}
