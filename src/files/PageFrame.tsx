import {copy} from '../copy.ts'

/** Only what the text has: the margins of a sheet of paper, as wide as it is read well. */
const PAPER =
  '<style>html{background:white}body{max-width:42rem;margin:0 auto;padding:2.5rem 2rem}</style>'

/** A page without scripts, forms or links out: `sandbox` gives it nothing. */
export function PageFrame({html, isPaper = false}: {html: string; isPaper?: boolean}) {
  return (
    <iframe
      title={copy.common.preview}
      sandbox=""
      srcDoc={isPaper ? `${html}${PAPER}` : html}
      className="min-h-0 w-full flex-1 bg-white"
    />
  )
}
