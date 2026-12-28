const IPV6_GROUPS = 8;
const IPV6_NETWORK_GROUPS = 4;
const HEX = 16;

export function network(ip: string) {
  if (!ip.includes(":")) return ip;
  const [head = "", tail = ""] = ip.toLowerCase().split("::");
  const headGroups = head === "" ? [] : head.split(":");
  const tailGroups = tail === "" ? [] : tail.split(":");
  const zeros = Array.from(
    { length: IPV6_GROUPS - headGroups.length - tailGroups.length },
    () => "0",
  );
  const groups = [...headGroups, ...zeros, ...tailGroups];
  return groups
    .slice(0, IPV6_NETWORK_GROUPS)
    .map((group) => Number.parseInt(group, HEX).toString(HEX))
    .join(":");
}
