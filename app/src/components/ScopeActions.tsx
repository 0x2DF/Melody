import { IoPlay, IoShuffle } from 'react-icons/io5'
import { queuePlay, type PlayScope } from '../ipc/player'
import { run } from '../run'
import { ActionMenu, type Action } from './ActionMenu'
import { Button } from './Button'
import { queueActions } from './queueActions'

/** Play and shuffle everything in a scope. */
export function ScopeActions({
  scope,
  play = false,
  shuffleLabel = 'Shuffle',
  extraActions = [],
}: {
  scope: PlayScope
  /** Album and artist pages also play in order and can be queued whole. */
  play?: boolean
  shuffleLabel?: string
  /** Added to the "More options" menu. */
  extraActions?: Action[]
}) {
  const button = 'flex items-center gap-2'
  return (
    <div className="flex items-center gap-2">
      {play && (
        <Button className={button} onClick={() => run(queuePlay(scope))}>
          <IoPlay aria-hidden /> Play
        </Button>
      )}
      <Button
        variant={play ? 'ghost' : 'primary'}
        className={button}
        onClick={() => run(queuePlay(scope, undefined, true))}
      >
        <IoShuffle aria-hidden /> {shuffleLabel}
      </Button>
      {play && (
        <ActionMenu label="More options" actions={[...queueActions(scope), ...extraActions]} />
      )}
    </div>
  )
}
