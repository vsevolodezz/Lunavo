import {Hct} from './hct/hct.js';
import {QuantizerCelebi} from './quantize/quantizer_celebi.js';
import {Score} from './score/score.js';
import {SchemeContent} from './scheme/scheme_content.js';
import {SchemeTonalSpot} from './scheme/scheme_tonal_spot.js';
import {SchemeVibrant} from './scheme/scheme_vibrant.js';
import {SchemeExpressive} from './scheme/scheme_expressive.js';
import {SchemeFidelity} from './scheme/scheme_fidelity.js';
import {SchemeNeutral} from './scheme/scheme_neutral.js';
import {SchemeMonochrome} from './scheme/scheme_monochrome.js';
const variants=[SchemeContent,SchemeTonalSpot,SchemeVibrant,SchemeExpressive,SchemeFidelity,SchemeNeutral,SchemeMonochrome];
const roles=['primary','onPrimary','primaryContainer','onPrimaryContainer','secondary','onSecondary','secondaryContainer','onSecondaryContainer','tertiary','onTertiary','tertiaryContainer','onTertiaryContainer','background','onBackground','surface','surfaceDim','surfaceBright','surfaceContainerLowest','surfaceContainerLow','surfaceContainer','surfaceContainerHigh','surfaceContainerHighest','onSurface','surfaceVariant','onSurfaceVariant','outline','outlineVariant','inverseSurface','inverseOnSurface','inversePrimary','surfaceTint','scrim','shadow','error','onError','errorContainer','onErrorContainer','primaryFixed','primaryFixedDim','onPrimaryFixed','onPrimaryFixedVariant','secondaryFixed','secondaryFixedDim','onSecondaryFixed','onSecondaryFixedVariant','tertiaryFixed','tertiaryFixedDim','onTertiaryFixed','onTertiaryFixedVariant','primaryPaletteKeyColor','secondaryPaletteKeyColor','tertiaryPaletteKeyColor','neutralPaletteKeyColor','neutralVariantPaletteKeyColor'] as const;
export function seed(pixels:number[]):number {return Score.score(QuantizerCelebi.quantize(pixels.map(x=>(x|0xff000000)>>>0),128),{fallbackColorARGB:0xff9c4dff})[0]&0xffffff;}
export function palette(seed:number,variant:number,dark:boolean):number[] {
 const scheme=new (variants[variant]??variants[0])(Hct.fromInt((seed|0xff000000)>>>0),dark,0,'2021','phone');
 return roles.map(role=>scheme[role]&0xffffff);
}
