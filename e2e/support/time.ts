export async function letTimePass(ms: number) {
  await new Promise((resolve) => setTimeout(resolve, ms));
}
