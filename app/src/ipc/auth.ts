import type { AuthState } from './generated/AuthState'
import type { Feature } from './generated/Feature'
import type { SignUpOutcome } from './generated/SignUpOutcome'
import type { Tier } from './generated/Tier'
import type { UserSession } from './generated/UserSession'
import { transport } from './transport'

export type { AuthState, Feature, SignUpOutcome, Tier, UserSession }

export const authState = () => transport().invoke<AuthState>('auth_state')

export const authSignUp = (email: string, password: string) =>
  transport().invoke<SignUpOutcome>('auth_sign_up', { email, password })

export const authSignInPassword = (email: string, password: string) =>
  transport().invoke<void>('auth_sign_in_password', { email, password })

export const authSignInMagicLink = (email: string) =>
  transport().invoke<void>('auth_sign_in_magic_link', { email })

export const authSignInGoogle = () => transport().invoke<void>('auth_sign_in_google')

export const authSignOut = () => transport().invoke<void>('auth_sign_out')

export const accountUpdate = (displayName: string) =>
  transport().invoke<void>('account_update', { displayName })

export const accountSetAvatar = () => transport().invoke<void>('account_set_avatar')

export const accountDelete = () => transport().invoke<void>('account_delete')

export const avatarSrc = (id: string) => transport().fileSrc(`avatar_${id}`, 'melodyimg')
