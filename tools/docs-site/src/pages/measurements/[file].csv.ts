import { measurementFiles, read } from "../../lib/repository.ts"

export const getStaticPaths = () =>
  measurementFiles.map((file) => ({ params: { file: file.slice(0, -4) }, props: { file } }))

export function GET({ props }: { props: { file: string } }) {
  return new Response(read(`docs/measurements/${props.file}`), {
    headers: { "Content-Type": "text/csv; charset=utf-8" },
  })
}
