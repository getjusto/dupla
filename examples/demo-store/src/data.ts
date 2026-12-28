/** Two made-up stores. Everything lives in memory and starts over with the server. */

export interface Product {
  id: string
  name: string
  category: string
  price: number
}

interface HomePage {
  headline: string
  text: string
}

export interface Store {
  id: string
  name: string
  color: string
  home: HomePage
  /** Prepared but not published, by draft id. */
  drafts: Map<string, HomePage>
  products: Product[]
  /** Sales of the last seven days, oldest first. */
  sales: number[]
}

export const stores: Store[] = [
  {
    id: 'miga',
    name: 'Miga',
    color: '#7c2d12',
    home: {headline: 'Pan de masa madre', text: 'Horneado cada mañana en el barrio.'},
    drafts: new Map(),
    products: [
      {id: 'hogaza', name: 'Hogaza de campo', category: 'Panes', price: 4500},
      {id: 'baguette', name: 'Baguette', category: 'Panes', price: 1900},
      {id: 'croissant', name: 'Croissant de mantequilla', category: 'Dulces', price: 2200},
      {id: 'rollo', name: 'Rollo de canela', category: 'Dulces', price: 2600},
    ],
    sales: [182_000, 201_500, 176_300, 224_800, 268_900, 341_200, 312_700],
  },
  {
    id: 'flora',
    name: 'Flora',
    color: '#14532d',
    home: {headline: 'Ramos de temporada', text: 'Flores frescas con entrega el mismo día.'},
    drafts: new Map(),
    products: [
      {id: 'ramo-chico', name: 'Ramo chico', category: 'Ramos', price: 14_900},
      {id: 'ramo-grande', name: 'Ramo grande', category: 'Ramos', price: 29_900},
      {id: 'planta', name: 'Suculenta en macetero', category: 'Plantas', price: 8900},
    ],
    sales: [96_000, 120_400, 88_100, 143_700, 190_200, 265_000, 158_300],
  },
]

export function findStore(id: string | null | undefined): Store | undefined {
  return stores.find(store => store.id === id)
}

export function priceText(price: number): string {
  return `$${price.toLocaleString('es-CL')}`
}
