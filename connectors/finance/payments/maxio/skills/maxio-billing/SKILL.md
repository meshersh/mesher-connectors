---
name: maxio-billing
description: "How to use the maxio connector (Maxio Advanced Billing, formerly Chargify): find subscriptions and read one with its components, payment profile and next renewal preview, create subscriptions, change a product or price point (at renewal or now with proration), set component quantities, change the default payment profile or billing date, cancel now or at the period's end, stop a cancellation, pause, resume or reactivate, find, read and save customers with their payment profiles, find invoices, list the product catalog with price points, and record metered usage, with worked request/response examples for findSubscriptions, getSubscription, createSubscription, changeSubscription, setSubscriptionState, findCustomers, getCustomer, saveCustomer, findInvoices, listCatalog and recordUsage. Use before working with Maxio or Chargify subscriptions, customers, invoices or usage through mesher, or when chaining its results in a workflow."
---

# Maxio Advanced Billing

| You want | Call | Read from the answer |
|---|---|---|
| Subscriptions in a state (past due, trialing, canceling) | `findSubscriptions` with `state` (`past_due`, `trialing`, `pending_cancellation`...) | `subscriptions[]`, `nextPage` |
| A customer's subscriptions by email or name | `findSubscriptions` with `query`, or `getCustomer` | `subscriptions[]` |
| The subscription your app calls X | `findSubscriptions` or `getSubscription` with `reference` | `subscriptions[0]`, or the subscription |
| Churn, signups or renewals in a period | `findSubscriptions` with `dateField` (`canceledAt`, `createdAt`, `currentPeriodEndsAt`), `since`, `until` | `subscriptions[]` |
| A subscription in full, and what it bills next | `getSubscription` | `product`, `components[]`, `paymentProfile`, `nextRenewal` (`totalAmountDueInCents`, `lineItems`) |
| The products, price points and components to sell | `listCatalog` | `products[].pricePoints[]`, `components[].pricePoints[]`, `site.currency` |
| To sign a customer up | `createSubscription` with `product`, and `customerId`, `customerReference` or `customer` | `subscription.id`, `state`, `nextAssessmentAt` |
| To upgrade or downgrade | `changeSubscription` with `product` (or `pricePoint`) and `when` (`renewal` or `now`) | `subscription`, `done` |
| To change seats or other quantities | `changeSubscription` with `components: [{componentId, quantity}]` | `allocations[]` (`payment` when charged at once) |
| To switch the card or bank account charged | `getCustomer` for `paymentProfiles`, then `changeSubscription` with `paymentProfileId` | `subscription` |
| To move the billing date or switch to invoicing | `changeSubscription` with `nextBillingAt`, `paymentCollectionMethod`, `netTerms` | `subscription.nextAssessmentAt` |
| To cancel (now or at the period's end) or undo it | `setSubscriptionState` with `action` `cancelNow`, `cancelAtPeriodEnd` or `stopCancellation` | `subscription.state`, `cancelAtEndOfPeriod` |
| To pause, resume or win back | `setSubscriptionState` with `pause` (`resumeAt`), `resume` or `reactivate` | `subscription.state` |
| A customer | `findCustomers` with `query` or `reference`, or `getCustomer` | `customers[]`, or the customer with `subscriptions` and `paymentProfiles` |
| To add or update a customer | `saveCustomer` (by `id`, or by `reference`: updates, or creates when none has it) | `created`, `customer` |
| Unpaid or recent invoices | `findInvoices` with `status: "open"`, `customerId`, `subscriptionId` or `since` | `invoices[]` (`dueAmount`, `publicUrl`) |
| An invoice's lines and payments | `findInvoices` with `uid` (or `details: true`) | `invoices[0].lineItems`, `payments` |
| To bill metered usage | `recordUsage` with `component` and `quantity` | `usage` |

- **Sign-in and site.** mesher sends HTTP Basic `<API key>:x` to
  `https://<subdomain>.chargify.com` (US) or `https://<subdomain>.ebilling.maxio.com` (EU:
  set the `region` input to `eu` in the connector's settings). A key works on its own site.
  Maxio answers a refused key and a subdomain with no site alike (`401 HTTP Basic: Access
  denied`): check both. `listCatalog`'s `site` names the site, its currency and whether it is
  a test site.
- **Money.** Subscription and renewal amounts are integers in cents (`...InCents`, in the
  site's or the subscription's `currency`); invoice amounts are decimal strings (`"72.95"`).
- **Ids, handles and references.** Products, price points and components take an id or a
  handle (`pro-monthly`, `seats`); `listCatalog` lists both. Subscriptions and customers take
  an `id` or the `reference` your app gave them. `findSubscriptions` `product` takes an id or
  the exact product name (Maxio does not filter by handle there).
- **Confirm before billing.** `createSubscription` can charge the customer at signup;
  `changeSubscription` with `when: "now"` or higher quantities can charge a prorated amount at
  once; `setSubscriptionState` `reactivate` and `resume` can charge; `recordUsage` adds to the
  next bill and `cancelNow` ends service. Confirm the change and its price with the user
  before calling, and never repeat a call that succeeded.
- **Product changes.** `when: "renewal"` (the default) schedules the change for the next
  renewal: nothing is billed now, `nextProductId` shows it, and `cancelProductChange: true`
  drops it. `when: "now"` migrates at once: with `preservePeriod` (default true) the billing
  date stays and the difference is prorated; `false` starts a new period at full price.
  Migrating to the product the subscription is already on fails.
- **changeSubscription steps.** It runs the settings update, then the migration, then the
  quantities, then the payment profile, and reads the subscription back. If a step is
  refused, the error names the steps already done: do not send those again. Quantities set
  quantity-based and on/off components (1 on, 0 off); metered usage goes through
  `recordUsage`.
- **Cancellations.** `cancelAtPeriodEnd` needs the site's Schedule Subscription Cancellation
  feature (`site.scheduleSubscriptionCancellationEnabled`); a past-due subscription cannot be
  scheduled. `reactivate` works on canceled and trial-ended subscriptions; `resumePeriod: true`
  continues the period it was canceled in when it has not ended. `pause` is refused within 24
  hours of the next renewal.
- **Lists.** Pages hold `limit` items (default 20, at most 200); `nextPage` is set while pages
  come full (Maxio gives no total). Dates (`since`, `until`) are days in the site's time zone:
  `2026-12-01`, `today`, `yesterday`, `7daysAgo`. Maxio runs at most 4 calls at a time per
  site: run calls one after another.
- **Payment details.** Cards and bank accounts show masked only. This connector never takes
  card numbers: a new card is added by the customer (Maxio's billing portal or hosted pages),
  then made the default with `changeSubscription` `paymentProfileId`.

## findSubscriptions

Finds subscriptions; each comes summarized with its customer and product. Pages come full until the last (Maxio gives no total).

Request (1):

```json
{
  "state": "past_due"
}
```

Response (1):

```json
{
  "subscriptions": [
    {
      "id": 61811402,
      "state": "past_due",
      "reference": "sub-quillstack-biz",
      "customer": {
        "id": 41055502,
        "firstName": "Omar",
        "lastName": "Haddad",
        "email": "omar@quillstack.example",
        "organization": "Quillstack",
        "reference": "quillstack-9"
      },
      "product": {
        "id": 6153302,
        "handle": "business-monthly",
        "name": "Business (monthly)"
      },
      "productPricePointId": 2104490,
      "productPriceInCents": 9900,
      "currency": "USD",
      "balanceInCents": 9900,
      "totalRevenueInCents": 19800,
      "paymentCollectionMethod": "automatic",
      "currentPeriodStartedAt": "2026-12-11T00:00:00-05:00",
      "currentPeriodEndsAt": "2027-01-11T00:00:00-05:00",
      "nextAssessmentAt": "2026-12-21T00:00:00-05:00",
      "trialEndedAt": null,
      "activatedAt": "2026-10-11T00:00:03-04:00",
      "createdAt": "2026-10-11T00:00:00-04:00",
      "canceledAt": null,
      "cancelAtEndOfPeriod": false,
      "delayedCancelAt": null,
      "scheduledCancellationAt": null,
      "onHoldAt": null,
      "automaticallyResumeAt": null,
      "expiresAt": null,
      "nextProductId": null,
      "nextProductPricePointId": null,
      "couponCodes": [],
      "url": "https://acme.chargify.com/subscriptions/61811402"
    }
  ],
  "nextPage": null
}
```

Request (2):

```json
{
  "query": "brightlane.io",
  "sort": "updatedAt",
  "direction": "desc",
  "limit": 2
}
```

Response (2):

```json
{
  "subscriptions": [
    {
      "id": 61803398,
      "state": "active",
      "reference": "sub-brightlane-pro",
      "customer": {
        "id": 41022871,
        "firstName": "Maya",
        "lastName": "Patel",
        "email": "maya.patel@brightlane.io",
        "organization": "Brightlane",
        "reference": "brightlane-001"
      },
      "product": {
        "id": 6153291,
        "handle": "pro-monthly",
        "name": "Pro (monthly)"
      },
      "productPricePointId": 2104475,
      "productPriceInCents": 4900,
      "currency": "USD",
      "balanceInCents": 0,
      "totalRevenueInCents": 58800,
      "paymentCollectionMethod": "automatic",
      "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
      "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
      "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
      "trialEndedAt": null,
      "activatedAt": "2025-06-02T10:14:25-04:00",
      "createdAt": "2025-06-02T10:14:22-04:00",
      "canceledAt": null,
      "cancelAtEndOfPeriod": false,
      "delayedCancelAt": null,
      "scheduledCancellationAt": null,
      "onHoldAt": null,
      "automaticallyResumeAt": null,
      "expiresAt": null,
      "nextProductId": null,
      "nextProductPricePointId": null,
      "couponCodes": [],
      "url": "https://acme.chargify.com/subscriptions/61803398"
    },
    {
      "id": 61820017,
      "state": "active",
      "reference": "sub-brightlane-starter",
      "customer": {
        "id": 41022871,
        "firstName": "Maya",
        "lastName": "Patel",
        "email": "maya.patel@brightlane.io",
        "organization": "Brightlane",
        "reference": "brightlane-001"
      },
      "product": {
        "id": 6153280,
        "handle": "starter-monthly",
        "name": "Starter (monthly)"
      },
      "productPricePointId": 2104460,
      "productPriceInCents": 1900,
      "currency": "USD",
      "balanceInCents": 0,
      "totalRevenueInCents": 5700,
      "paymentCollectionMethod": "automatic",
      "currentPeriodStartedAt": "2026-12-20T13:00:00-05:00",
      "currentPeriodEndsAt": "2027-01-20T13:00:00-05:00",
      "nextAssessmentAt": "2027-01-20T13:00:00-05:00",
      "trialEndedAt": null,
      "activatedAt": "2026-09-20T13:00:02-04:00",
      "createdAt": "2026-09-20T13:00:00-04:00",
      "canceledAt": null,
      "cancelAtEndOfPeriod": false,
      "delayedCancelAt": null,
      "scheduledCancellationAt": null,
      "onHoldAt": null,
      "automaticallyResumeAt": null,
      "expiresAt": null,
      "nextProductId": null,
      "nextProductPricePointId": null,
      "couponCodes": [],
      "url": "https://acme.chargify.com/subscriptions/61820017"
    }
  ],
  "nextPage": 2
}
```

Request (3):

```json
{
  "reference": "sub-brightlane-pro"
}
```

Response (3):

```json
{
  "subscriptions": [
    {
      "id": 61803398,
      "state": "active",
      "reference": "sub-brightlane-pro",
      "customer": {
        "id": 41022871,
        "firstName": "Maya",
        "lastName": "Patel",
        "email": "maya.patel@brightlane.io",
        "organization": "Brightlane",
        "reference": "brightlane-001"
      },
      "product": {
        "id": 6153291,
        "handle": "pro-monthly",
        "name": "Pro (monthly)"
      },
      "productPricePointId": 2104475,
      "productPriceInCents": 4900,
      "currency": "USD",
      "balanceInCents": 0,
      "totalRevenueInCents": 58800,
      "paymentCollectionMethod": "automatic",
      "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
      "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
      "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
      "trialEndedAt": null,
      "activatedAt": "2025-06-02T10:14:25-04:00",
      "createdAt": "2025-06-02T10:14:22-04:00",
      "canceledAt": null,
      "cancelAtEndOfPeriod": false,
      "delayedCancelAt": null,
      "scheduledCancellationAt": null,
      "onHoldAt": null,
      "automaticallyResumeAt": null,
      "expiresAt": null,
      "nextProductId": null,
      "nextProductPricePointId": null,
      "couponCodes": [],
      "url": "https://acme.chargify.com/subscriptions/61803398"
    }
  ],
  "nextPage": null
}
```

Request (4):

```json
{
  "state": "canceled",
  "dateField": "canceledAt",
  "since": "30daysAgo"
}
```

Response (4):

```json
{
  "subscriptions": [
    {
      "id": 61837765,
      "state": "canceled",
      "reference": "sub-northwind-team",
      "customer": {
        "id": 41388120,
        "firstName": "Jonas",
        "lastName": "Berg",
        "email": "jonas@northwind.example",
        "organization": "Northwind Freight",
        "reference": "northwind-77"
      },
      "product": {
        "id": 6153350,
        "handle": "team-annual",
        "name": "Team (annual)"
      },
      "productPricePointId": 2104612,
      "productPriceInCents": 99000,
      "currency": "USD",
      "balanceInCents": 0,
      "totalRevenueInCents": 99000,
      "paymentCollectionMethod": "remittance",
      "currentPeriodStartedAt": "2026-03-02T09:15:00-05:00",
      "currentPeriodEndsAt": "2027-03-02T09:15:00-05:00",
      "nextAssessmentAt": null,
      "trialEndedAt": null,
      "activatedAt": "2026-03-02T09:15:01-05:00",
      "createdAt": "2026-03-02T09:15:00-05:00",
      "canceledAt": "2026-12-18T16:20:00-05:00",
      "cancelAtEndOfPeriod": false,
      "delayedCancelAt": null,
      "scheduledCancellationAt": null,
      "onHoldAt": null,
      "automaticallyResumeAt": null,
      "expiresAt": null,
      "nextProductId": null,
      "nextProductPricePointId": null,
      "couponCodes": [],
      "url": "https://acme.chargify.com/subscriptions/61837765"
    }
  ],
  "nextPage": null
}
```

## getSubscription

Reads one subscription by id or reference, with its components and, while it renews, a preview of the next renewal (computed, nothing is billed).

Request (1):

```json
{
  "id": 61803398
}
```

Response (1):

```json
{
  "id": 61803398,
  "state": "active",
  "reference": "sub-brightlane-pro",
  "customer": {
    "id": 41022871,
    "firstName": "Maya",
    "lastName": "Patel",
    "email": "maya.patel@brightlane.io",
    "organization": "Brightlane",
    "reference": "brightlane-001",
    "phone": "+1 212 555 0187",
    "country": "US"
  },
  "product": {
    "id": 6153291,
    "handle": "pro-monthly",
    "name": "Pro (monthly)",
    "interval": 1,
    "intervalUnit": "month"
  },
  "productPricePointId": 2104475,
  "productPriceInCents": 4900,
  "currency": "USD",
  "balanceInCents": 0,
  "totalRevenueInCents": 58800,
  "paymentCollectionMethod": "automatic",
  "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
  "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
  "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
  "trialEndedAt": null,
  "activatedAt": "2025-06-02T10:14:25-04:00",
  "createdAt": "2025-06-02T10:14:22-04:00",
  "canceledAt": null,
  "cancelAtEndOfPeriod": false,
  "delayedCancelAt": null,
  "scheduledCancellationAt": null,
  "onHoldAt": null,
  "automaticallyResumeAt": null,
  "expiresAt": null,
  "nextProductId": null,
  "nextProductPricePointId": null,
  "couponCodes": [],
  "url": "https://acme.chargify.com/subscriptions/61803398",
  "previousState": "active",
  "currentBillingAmountInCents": 6700,
  "creditBalanceInCents": 0,
  "prepaymentBalanceInCents": 0,
  "signupRevenue": "49.00",
  "netTerms": null,
  "snapDay": null,
  "receivesInvoiceEmails": true,
  "cancellationMessage": null,
  "cancellationMethod": null,
  "reasonCode": null,
  "paymentProfile": {
    "id": 10293847,
    "paymentType": "credit_card",
    "firstName": "Maya",
    "lastName": "Patel",
    "maskedCardNumber": "XXXX-XXXX-XXXX-4242",
    "cardType": "visa",
    "expirationMonth": 8,
    "expirationYear": 2028,
    "maskedBankAccountNumber": null,
    "bankName": null,
    "bankAccountType": null,
    "billingCountry": "US",
    "currentVault": "stripe_connect"
  },
  "components": [
    {
      "componentId": 1873301,
      "componentHandle": "seats",
      "name": "Seats",
      "kind": "quantity_based_component",
      "unitName": "seat",
      "allocatedQuantity": 12,
      "unitBalance": 0,
      "enabled": true,
      "pricePointId": 2205001,
      "pricePointHandle": "seats-standard",
      "pricingScheme": "per_unit",
      "archivedAt": null
    },
    {
      "componentId": 1873355,
      "componentHandle": "api-calls",
      "name": "API calls",
      "kind": "metered_component",
      "unitName": "call",
      "allocatedQuantity": 0,
      "unitBalance": 18400,
      "enabled": false,
      "pricePointId": 2205030,
      "pricePointHandle": "api-calls-standard",
      "pricingScheme": "tiered",
      "archivedAt": null
    }
  ],
  "nextRenewal": {
    "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
    "subtotalInCents": 6740,
    "totalDiscountInCents": 0,
    "totalTaxInCents": 598,
    "totalInCents": 7338,
    "existingBalanceInCents": 0,
    "totalAmountDueInCents": 7338,
    "uncalculatedTaxes": false,
    "lineItems": [
      {
        "kind": "baseline",
        "memo": "Pro (monthly) (01/02/2027 - 02/02/2027)",
        "amountInCents": 4900,
        "discountAmountInCents": 0,
        "productHandle": "pro-monthly",
        "componentHandle": null,
        "periodRangeStart": "01/02/2027",
        "periodRangeEnd": "02/02/2027"
      },
      {
        "kind": "quantity_based_component",
        "memo": "Seats: 12 seats",
        "amountInCents": 1800,
        "discountAmountInCents": 0,
        "productHandle": null,
        "componentHandle": "seats",
        "periodRangeStart": "01/02/2027",
        "periodRangeEnd": "02/02/2027"
      },
      {
        "kind": "metered_component",
        "memo": "API calls: 18400 calls",
        "amountInCents": 40,
        "discountAmountInCents": 0,
        "productHandle": null,
        "componentHandle": "api-calls",
        "periodRangeStart": "12/02/2026",
        "periodRangeEnd": "01/02/2027"
      }
    ]
  }
}
```

Request (2):

```json
{
  "reference": "sub-northwind-team"
}
```

Response (2):

```json
{
  "id": 61837765,
  "state": "canceled",
  "reference": "sub-northwind-team",
  "customer": {
    "id": 41388120,
    "firstName": "Jonas",
    "lastName": "Berg",
    "email": "jonas@northwind.example",
    "organization": "Northwind Freight",
    "reference": "northwind-77",
    "phone": null,
    "country": "SE"
  },
  "product": {
    "id": 6153350,
    "handle": "team-annual",
    "name": "Team (annual)",
    "interval": 1,
    "intervalUnit": "year"
  },
  "productPricePointId": 2104612,
  "productPriceInCents": 99000,
  "currency": "USD",
  "balanceInCents": 0,
  "totalRevenueInCents": 99000,
  "paymentCollectionMethod": "remittance",
  "currentPeriodStartedAt": "2026-03-02T09:15:00-05:00",
  "currentPeriodEndsAt": "2027-03-02T09:15:00-05:00",
  "nextAssessmentAt": null,
  "trialEndedAt": null,
  "activatedAt": "2026-03-02T09:15:01-05:00",
  "createdAt": "2026-03-02T09:15:00-05:00",
  "canceledAt": "2026-12-18T16:20:00-05:00",
  "cancelAtEndOfPeriod": false,
  "delayedCancelAt": null,
  "scheduledCancellationAt": null,
  "onHoldAt": null,
  "automaticallyResumeAt": null,
  "expiresAt": null,
  "nextProductId": null,
  "nextProductPricePointId": null,
  "couponCodes": [],
  "url": "https://acme.chargify.com/subscriptions/61837765",
  "previousState": "active",
  "currentBillingAmountInCents": 99000,
  "creditBalanceInCents": 0,
  "prepaymentBalanceInCents": 0,
  "signupRevenue": "0.00",
  "netTerms": 30,
  "snapDay": null,
  "receivesInvoiceEmails": true,
  "cancellationMessage": "Budget freeze until Q1",
  "cancellationMethod": "merchant_api",
  "reasonCode": "budget",
  "paymentProfile": null,
  "components": [],
  "nextRenewal": null
}
```

## createSubscription

Creates a subscription. Maxio may charge the customer's payment profile at once (a signup payment): confirm product, price and customer with the user first.

Request (1):

```json
{
  "product": "pro-monthly",
  "customerReference": "brightlane-001",
  "paymentProfileId": 10293847,
  "components": [
    {
      "component": "seats",
      "quantity": 12
    }
  ],
  "couponCodes": [
    "WELCOME20"
  ]
}
```

Response (1):

```json
{
  "subscription": {
    "id": 61837790,
    "state": "active",
    "reference": null,
    "customer": {
      "id": 41022871,
      "firstName": "Maya",
      "lastName": "Patel",
      "email": "maya.patel@brightlane.io",
      "organization": "Brightlane",
      "reference": "brightlane-001"
    },
    "product": {
      "id": 6153291,
      "handle": "pro-monthly",
      "name": "Pro (monthly)"
    },
    "productPricePointId": 2104475,
    "productPriceInCents": 4900,
    "currency": "USD",
    "balanceInCents": 0,
    "totalRevenueInCents": 5360,
    "paymentCollectionMethod": "automatic",
    "currentPeriodStartedAt": "2026-12-20T09:40:00-05:00",
    "currentPeriodEndsAt": "2027-01-20T09:40:00-05:00",
    "nextAssessmentAt": "2027-01-20T09:40:00-05:00",
    "trialEndedAt": null,
    "activatedAt": "2026-12-20T09:40:02-05:00",
    "createdAt": "2026-12-20T09:40:00-05:00",
    "canceledAt": null,
    "cancelAtEndOfPeriod": false,
    "delayedCancelAt": null,
    "scheduledCancellationAt": null,
    "onHoldAt": null,
    "automaticallyResumeAt": null,
    "expiresAt": null,
    "nextProductId": null,
    "nextProductPricePointId": null,
    "couponCodes": [
      "WELCOME20"
    ],
    "url": "https://acme.chargify.com/subscriptions/61837790"
  }
}
```

Request (2):

```json
{
  "product": "team-annual",
  "pricePoint": "annual-2026",
  "customer": {
    "firstName": "Jonas",
    "lastName": "Berg",
    "email": "jonas@northwind.example",
    "organization": "Northwind Freight",
    "reference": "northwind-77",
    "country": "SE"
  },
  "paymentCollectionMethod": "remittance",
  "netTerms": 30,
  "reference": "sub-northwind-team"
}
```

Response (2):

```json
{
  "subscription": {
    "id": 61837765,
    "state": "active",
    "reference": "sub-northwind-team",
    "customer": {
      "id": 41388120,
      "firstName": "Jonas",
      "lastName": "Berg",
      "email": "jonas@northwind.example",
      "organization": "Northwind Freight",
      "reference": "northwind-77"
    },
    "product": {
      "id": 6153350,
      "handle": "team-annual",
      "name": "Team (annual)"
    },
    "productPricePointId": 2104612,
    "productPriceInCents": 99000,
    "currency": "USD",
    "balanceInCents": 99000,
    "totalRevenueInCents": 0,
    "paymentCollectionMethod": "remittance",
    "currentPeriodStartedAt": "2026-12-20T09:15:00-05:00",
    "currentPeriodEndsAt": "2027-12-20T09:15:00-05:00",
    "nextAssessmentAt": "2027-12-20T09:15:00-05:00",
    "trialEndedAt": null,
    "activatedAt": "2026-12-20T09:15:01-05:00",
    "createdAt": "2026-12-20T09:15:00-05:00",
    "canceledAt": null,
    "cancelAtEndOfPeriod": false,
    "delayedCancelAt": null,
    "scheduledCancellationAt": null,
    "onHoldAt": null,
    "automaticallyResumeAt": null,
    "expiresAt": null,
    "nextProductId": null,
    "nextProductPricePointId": null,
    "couponCodes": [],
    "url": "https://acme.chargify.com/subscriptions/61837765"
  }
}
```

## changeSubscription

Changes a subscription in one call. Steps run in this order: the settings update (with a change at renewal), the migration (a change now), the component quantities, the payment profile; then it is read back. A change now and higher quantities can charge the customer at once: confirm with the user first.

Request (1):

```json
{
  "id": 61803398,
  "product": "business-monthly",
  "when": "now",
  "components": [
    {
      "componentId": 1873301,
      "quantity": 20
    }
  ],
  "memo": "Upgrade to Business, 20 seats"
}
```

Response (1):

```json
{
  "subscription": {
    "id": 61803398,
    "state": "active",
    "reference": "sub-brightlane-pro",
    "customer": {
      "id": 41022871,
      "firstName": "Maya",
      "lastName": "Patel",
      "email": "maya.patel@brightlane.io",
      "organization": "Brightlane",
      "reference": "brightlane-001"
    },
    "product": {
      "id": 6153302,
      "handle": "business-monthly",
      "name": "Business (monthly)"
    },
    "productPricePointId": 2104490,
    "productPriceInCents": 9900,
    "currency": "USD",
    "balanceInCents": 0,
    "totalRevenueInCents": 63600,
    "paymentCollectionMethod": "automatic",
    "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
    "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
    "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
    "trialEndedAt": null,
    "activatedAt": "2025-06-02T10:14:25-04:00",
    "createdAt": "2025-06-02T10:14:22-04:00",
    "canceledAt": null,
    "cancelAtEndOfPeriod": false,
    "delayedCancelAt": null,
    "scheduledCancellationAt": null,
    "onHoldAt": null,
    "automaticallyResumeAt": null,
    "expiresAt": null,
    "nextProductId": null,
    "nextProductPricePointId": null,
    "couponCodes": [],
    "url": "https://acme.chargify.com/subscriptions/61803398"
  },
  "done": [
    "the product change now",
    "the component quantities"
  ],
  "allocations": [
    {
      "componentId": 1873301,
      "quantity": 20,
      "previousQuantity": 12,
      "pricePointId": 2205001,
      "memo": "Upgrade to Business, 20 seats",
      "timestamp": "2026-12-20T15:22:44Z",
      "payment": {
        "id": 165473487,
        "amount_in_cents": 1032,
        "success": true,
        "memo": "Payment for: Prorated component allocation changes."
      }
    }
  ]
}
```

Request (2):

```json
{
  "reference": "sub-brightlane-pro",
  "product": "starter-monthly",
  "nextBillingAt": "2027-01-01T00:00:00-05:00"
}
```

Response (2):

```json
{
  "subscription": {
    "id": 61803398,
    "state": "active",
    "reference": "sub-brightlane-pro",
    "customer": {
      "id": 41022871,
      "firstName": "Maya",
      "lastName": "Patel",
      "email": "maya.patel@brightlane.io",
      "organization": "Brightlane",
      "reference": "brightlane-001"
    },
    "product": {
      "id": 6153291,
      "handle": "pro-monthly",
      "name": "Pro (monthly)"
    },
    "productPricePointId": 2104475,
    "productPriceInCents": 4900,
    "currency": "USD",
    "balanceInCents": 0,
    "totalRevenueInCents": 58800,
    "paymentCollectionMethod": "automatic",
    "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
    "currentPeriodEndsAt": "2027-01-01T00:00:00-05:00",
    "nextAssessmentAt": "2027-01-01T00:00:00-05:00",
    "trialEndedAt": null,
    "activatedAt": "2025-06-02T10:14:25-04:00",
    "createdAt": "2025-06-02T10:14:22-04:00",
    "canceledAt": null,
    "cancelAtEndOfPeriod": false,
    "delayedCancelAt": null,
    "scheduledCancellationAt": null,
    "onHoldAt": null,
    "automaticallyResumeAt": null,
    "expiresAt": null,
    "nextProductId": 6153280,
    "nextProductPricePointId": 2104460,
    "couponCodes": [],
    "url": "https://acme.chargify.com/subscriptions/61803398"
  },
  "done": [
    "settings and the product change at renewal"
  ],
  "allocations": null
}
```

Request (3):

```json
{
  "id": 61803398,
  "paymentProfileId": 10293999
}
```

Response (3):

```json
{
  "subscription": {
    "id": 61803398,
    "state": "active",
    "reference": "sub-brightlane-pro",
    "customer": {
      "id": 41022871,
      "firstName": "Maya",
      "lastName": "Patel",
      "email": "maya.patel@brightlane.io",
      "organization": "Brightlane",
      "reference": "brightlane-001"
    },
    "product": {
      "id": 6153291,
      "handle": "pro-monthly",
      "name": "Pro (monthly)"
    },
    "productPricePointId": 2104475,
    "productPriceInCents": 4900,
    "currency": "USD",
    "balanceInCents": 0,
    "totalRevenueInCents": 58800,
    "paymentCollectionMethod": "automatic",
    "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
    "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
    "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
    "trialEndedAt": null,
    "activatedAt": "2025-06-02T10:14:25-04:00",
    "createdAt": "2025-06-02T10:14:22-04:00",
    "canceledAt": null,
    "cancelAtEndOfPeriod": false,
    "delayedCancelAt": null,
    "scheduledCancellationAt": null,
    "onHoldAt": null,
    "automaticallyResumeAt": null,
    "expiresAt": null,
    "nextProductId": null,
    "nextProductPricePointId": null,
    "couponCodes": [],
    "url": "https://acme.chargify.com/subscriptions/61803398"
  },
  "done": [
    "the default payment profile"
  ],
  "allocations": null
}
```

## setSubscriptionState

Moves a subscription between states. Reactivating and resuming can charge the customer at once, and canceling now ends service: confirm with the user first.

Request (1):

```json
{
  "id": 61803398,
  "action": "cancelAtPeriodEnd",
  "message": "Moving to an in-house tool",
  "reasonCode": "switching"
}
```

Response (1):

```json
{
  "action": "cancelAtPeriodEnd",
  "message": "This subscription will be canceled at the end of the current billing period",
  "subscription": {
    "id": 61803398,
    "state": "active",
    "reference": "sub-brightlane-pro",
    "customer": {
      "id": 41022871,
      "firstName": "Maya",
      "lastName": "Patel",
      "email": "maya.patel@brightlane.io",
      "organization": "Brightlane",
      "reference": "brightlane-001"
    },
    "product": {
      "id": 6153291,
      "handle": "pro-monthly",
      "name": "Pro (monthly)"
    },
    "productPricePointId": 2104475,
    "productPriceInCents": 4900,
    "currency": "USD",
    "balanceInCents": 0,
    "totalRevenueInCents": 58800,
    "paymentCollectionMethod": "automatic",
    "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
    "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
    "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
    "trialEndedAt": null,
    "activatedAt": "2025-06-02T10:14:25-04:00",
    "createdAt": "2025-06-02T10:14:22-04:00",
    "canceledAt": null,
    "cancelAtEndOfPeriod": true,
    "delayedCancelAt": "2027-01-02T10:14:22-05:00",
    "scheduledCancellationAt": null,
    "onHoldAt": null,
    "automaticallyResumeAt": null,
    "expiresAt": null,
    "nextProductId": null,
    "nextProductPricePointId": null,
    "couponCodes": [],
    "url": "https://acme.chargify.com/subscriptions/61803398"
  }
}
```

Request (2):

```json
{
  "id": 61803398,
  "action": "stopCancellation"
}
```

Response (2):

```json
{
  "action": "stopCancellation",
  "message": "This subscription will no longer be canceled",
  "subscription": {
    "id": 61803398,
    "state": "active",
    "reference": "sub-brightlane-pro",
    "customer": {
      "id": 41022871,
      "firstName": "Maya",
      "lastName": "Patel",
      "email": "maya.patel@brightlane.io",
      "organization": "Brightlane",
      "reference": "brightlane-001"
    },
    "product": {
      "id": 6153291,
      "handle": "pro-monthly",
      "name": "Pro (monthly)"
    },
    "productPricePointId": 2104475,
    "productPriceInCents": 4900,
    "currency": "USD",
    "balanceInCents": 0,
    "totalRevenueInCents": 58800,
    "paymentCollectionMethod": "automatic",
    "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
    "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
    "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
    "trialEndedAt": null,
    "activatedAt": "2025-06-02T10:14:25-04:00",
    "createdAt": "2025-06-02T10:14:22-04:00",
    "canceledAt": null,
    "cancelAtEndOfPeriod": false,
    "delayedCancelAt": null,
    "scheduledCancellationAt": null,
    "onHoldAt": null,
    "automaticallyResumeAt": null,
    "expiresAt": null,
    "nextProductId": null,
    "nextProductPricePointId": null,
    "couponCodes": [],
    "url": "https://acme.chargify.com/subscriptions/61803398"
  }
}
```

Request (3):

```json
{
  "reference": "sub-northwind-team",
  "action": "reactivate",
  "resumePeriod": true
}
```

Response (3):

```json
{
  "action": "reactivate",
  "message": null,
  "subscription": {
    "id": 61837765,
    "state": "active",
    "reference": "sub-northwind-team",
    "customer": {
      "id": 41388120,
      "firstName": "Jonas",
      "lastName": "Berg",
      "email": "jonas@northwind.example",
      "organization": "Northwind Freight",
      "reference": "northwind-77"
    },
    "product": {
      "id": 6153350,
      "handle": "team-annual",
      "name": "Team (annual)"
    },
    "productPricePointId": 2104612,
    "productPriceInCents": 99000,
    "currency": "USD",
    "balanceInCents": 0,
    "totalRevenueInCents": 99000,
    "paymentCollectionMethod": "remittance",
    "currentPeriodStartedAt": "2026-03-02T09:15:00-05:00",
    "currentPeriodEndsAt": "2027-03-02T09:15:00-05:00",
    "nextAssessmentAt": "2027-03-02T09:15:00-05:00",
    "trialEndedAt": null,
    "activatedAt": "2026-03-02T09:15:01-05:00",
    "createdAt": "2026-03-02T09:15:00-05:00",
    "canceledAt": null,
    "cancelAtEndOfPeriod": false,
    "delayedCancelAt": null,
    "scheduledCancellationAt": null,
    "onHoldAt": null,
    "automaticallyResumeAt": null,
    "expiresAt": null,
    "nextProductId": null,
    "nextProductPricePointId": null,
    "couponCodes": [],
    "url": "https://acme.chargify.com/subscriptions/61837765"
  }
}
```

Request (4):

```json
{
  "id": 61803398,
  "action": "pause",
  "resumeAt": "2027-02-01T00:00:00-05:00"
}
```

Response (4):

```json
{
  "action": "pause",
  "message": null,
  "subscription": {
    "id": 61803398,
    "state": "on_hold",
    "reference": "sub-brightlane-pro",
    "customer": {
      "id": 41022871,
      "firstName": "Maya",
      "lastName": "Patel",
      "email": "maya.patel@brightlane.io",
      "organization": "Brightlane",
      "reference": "brightlane-001"
    },
    "product": {
      "id": 6153291,
      "handle": "pro-monthly",
      "name": "Pro (monthly)"
    },
    "productPricePointId": 2104475,
    "productPriceInCents": 4900,
    "currency": "USD",
    "balanceInCents": 0,
    "totalRevenueInCents": 58800,
    "paymentCollectionMethod": "automatic",
    "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
    "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
    "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
    "trialEndedAt": null,
    "activatedAt": "2025-06-02T10:14:25-04:00",
    "createdAt": "2025-06-02T10:14:22-04:00",
    "canceledAt": null,
    "cancelAtEndOfPeriod": false,
    "delayedCancelAt": null,
    "scheduledCancellationAt": null,
    "onHoldAt": "2026-12-20T11:10:00-05:00",
    "automaticallyResumeAt": "2027-02-01T00:00:00-05:00",
    "expiresAt": null,
    "nextProductId": null,
    "nextProductPricePointId": null,
    "couponCodes": [],
    "url": "https://acme.chargify.com/subscriptions/61803398"
  }
}
```

Request (5):

```json
{
  "id": 61803398,
  "action": "cancelNow"
}
```

Response (5):

```json
{
  "action": "cancelNow",
  "message": null,
  "subscription": {
    "id": 61803398,
    "state": "canceled",
    "reference": "sub-brightlane-pro",
    "customer": {
      "id": 41022871,
      "firstName": "Maya",
      "lastName": "Patel",
      "email": "maya.patel@brightlane.io",
      "organization": "Brightlane",
      "reference": "brightlane-001"
    },
    "product": {
      "id": 6153291,
      "handle": "pro-monthly",
      "name": "Pro (monthly)"
    },
    "productPricePointId": 2104475,
    "productPriceInCents": 4900,
    "currency": "USD",
    "balanceInCents": 0,
    "totalRevenueInCents": 58800,
    "paymentCollectionMethod": "automatic",
    "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
    "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
    "nextAssessmentAt": null,
    "trialEndedAt": null,
    "activatedAt": "2025-06-02T10:14:25-04:00",
    "createdAt": "2025-06-02T10:14:22-04:00",
    "canceledAt": "2026-12-20T11:20:00-05:00",
    "cancelAtEndOfPeriod": false,
    "delayedCancelAt": null,
    "scheduledCancellationAt": null,
    "onHoldAt": null,
    "automaticallyResumeAt": null,
    "expiresAt": null,
    "nextProductId": null,
    "nextProductPricePointId": null,
    "couponCodes": [],
    "url": "https://acme.chargify.com/subscriptions/61803398"
  }
}
```

## findCustomers

Finds customers. Pages come full until the last.

Request (1):

```json
{
  "query": "brightlane"
}
```

Response (1):

```json
{
  "customers": [
    {
      "id": 41022871,
      "firstName": "Maya",
      "lastName": "Patel",
      "email": "maya.patel@brightlane.io",
      "ccEmails": "billing@brightlane.io",
      "organization": "Brightlane",
      "reference": "brightlane-001",
      "phone": "+1 212 555 0187",
      "address": "88 Hudson Street",
      "address2": "Floor 4",
      "city": "New York",
      "state": "NY",
      "zip": "10013",
      "country": "US",
      "vatNumber": null,
      "taxExempt": false,
      "locale": "en-US",
      "parentId": null,
      "createdAt": "2025-06-02T10:14:22-04:00",
      "updatedAt": "2026-11-30T08:41:05-05:00",
      "url": "https://acme.chargify.com/customers/41022871"
    }
  ],
  "nextPage": null
}
```

Request (2):

```json
{
  "reference": "northwind-77"
}
```

Response (2):

```json
{
  "customers": [
    {
      "id": 41388120,
      "firstName": "Jonas",
      "lastName": "Berg",
      "email": "jonas@northwind.example",
      "ccEmails": null,
      "organization": "Northwind Freight",
      "reference": "northwind-77",
      "phone": null,
      "address": null,
      "address2": null,
      "city": null,
      "state": null,
      "zip": null,
      "country": "SE",
      "vatNumber": null,
      "taxExempt": false,
      "locale": null,
      "parentId": null,
      "createdAt": "2026-12-14T09:02:11-05:00",
      "updatedAt": "2026-12-14T09:02:11-05:00",
      "url": "https://acme.chargify.com/customers/41388120"
    }
  ],
  "nextPage": null
}
```

Request (3):

```json
{
  "since": "7daysAgo",
  "direction": "desc",
  "limit": 2
}
```

Response (3):

```json
{
  "customers": [
    {
      "id": 41402233,
      "firstName": "Lena",
      "lastName": "Okafor",
      "email": "lena@kitepoint.example",
      "ccEmails": null,
      "organization": "Kitepoint",
      "reference": "kitepoint-12",
      "phone": null,
      "address": null,
      "address2": null,
      "city": null,
      "state": null,
      "zip": null,
      "country": null,
      "vatNumber": null,
      "taxExempt": false,
      "locale": null,
      "parentId": null,
      "createdAt": "2026-12-20T09:30:00-05:00",
      "updatedAt": "2026-12-20T09:30:00-05:00",
      "url": "https://acme.chargify.com/customers/41402233"
    },
    {
      "id": 41388120,
      "firstName": "Jonas",
      "lastName": "Berg",
      "email": "jonas@northwind.example",
      "ccEmails": null,
      "organization": "Northwind Freight",
      "reference": "northwind-77",
      "phone": null,
      "address": null,
      "address2": null,
      "city": null,
      "state": null,
      "zip": null,
      "country": "SE",
      "vatNumber": null,
      "taxExempt": false,
      "locale": null,
      "parentId": null,
      "createdAt": "2026-12-14T09:02:11-05:00",
      "updatedAt": "2026-12-14T09:02:11-05:00",
      "url": "https://acme.chargify.com/customers/41388120"
    }
  ],
  "nextPage": 2
}
```

## getCustomer

Reads one customer with their subscriptions and payment profiles.

Request (1):

```json
{
  "id": 41022871
}
```

Response (1):

```json
{
  "id": 41022871,
  "firstName": "Maya",
  "lastName": "Patel",
  "email": "maya.patel@brightlane.io",
  "ccEmails": "billing@brightlane.io",
  "organization": "Brightlane",
  "reference": "brightlane-001",
  "phone": "+1 212 555 0187",
  "address": "88 Hudson Street",
  "address2": "Floor 4",
  "city": "New York",
  "state": "NY",
  "zip": "10013",
  "country": "US",
  "vatNumber": null,
  "taxExempt": false,
  "locale": "en-US",
  "parentId": null,
  "createdAt": "2025-06-02T10:14:22-04:00",
  "updatedAt": "2026-11-30T08:41:05-05:00",
  "url": "https://acme.chargify.com/customers/41022871",
  "subscriptions": [
    {
      "id": 61803398,
      "state": "active",
      "reference": "sub-brightlane-pro",
      "customer": {
        "id": 41022871,
        "firstName": "Maya",
        "lastName": "Patel",
        "email": "maya.patel@brightlane.io",
        "organization": "Brightlane",
        "reference": "brightlane-001"
      },
      "product": {
        "id": 6153291,
        "handle": "pro-monthly",
        "name": "Pro (monthly)"
      },
      "productPricePointId": 2104475,
      "productPriceInCents": 4900,
      "currency": "USD",
      "balanceInCents": 0,
      "totalRevenueInCents": 58800,
      "paymentCollectionMethod": "automatic",
      "currentPeriodStartedAt": "2026-12-02T10:14:22-05:00",
      "currentPeriodEndsAt": "2027-01-02T10:14:22-05:00",
      "nextAssessmentAt": "2027-01-02T10:14:22-05:00",
      "trialEndedAt": null,
      "activatedAt": "2025-06-02T10:14:25-04:00",
      "createdAt": "2025-06-02T10:14:22-04:00",
      "canceledAt": null,
      "cancelAtEndOfPeriod": false,
      "delayedCancelAt": null,
      "scheduledCancellationAt": null,
      "onHoldAt": null,
      "automaticallyResumeAt": null,
      "expiresAt": null,
      "nextProductId": null,
      "nextProductPricePointId": null,
      "couponCodes": [],
      "url": "https://acme.chargify.com/subscriptions/61803398"
    },
    {
      "id": 61820017,
      "state": "active",
      "reference": "sub-brightlane-starter",
      "customer": {
        "id": 41022871,
        "firstName": "Maya",
        "lastName": "Patel",
        "email": "maya.patel@brightlane.io",
        "organization": "Brightlane",
        "reference": "brightlane-001"
      },
      "product": {
        "id": 6153280,
        "handle": "starter-monthly",
        "name": "Starter (monthly)"
      },
      "productPricePointId": 2104460,
      "productPriceInCents": 1900,
      "currency": "USD",
      "balanceInCents": 0,
      "totalRevenueInCents": 5700,
      "paymentCollectionMethod": "automatic",
      "currentPeriodStartedAt": "2026-12-20T13:00:00-05:00",
      "currentPeriodEndsAt": "2027-01-20T13:00:00-05:00",
      "nextAssessmentAt": "2027-01-20T13:00:00-05:00",
      "trialEndedAt": null,
      "activatedAt": "2026-09-20T13:00:02-04:00",
      "createdAt": "2026-09-20T13:00:00-04:00",
      "canceledAt": null,
      "cancelAtEndOfPeriod": false,
      "delayedCancelAt": null,
      "scheduledCancellationAt": null,
      "onHoldAt": null,
      "automaticallyResumeAt": null,
      "expiresAt": null,
      "nextProductId": null,
      "nextProductPricePointId": null,
      "couponCodes": [],
      "url": "https://acme.chargify.com/subscriptions/61820017"
    }
  ],
  "paymentProfiles": [
    {
      "id": 10293847,
      "paymentType": "credit_card",
      "firstName": "Maya",
      "lastName": "Patel",
      "maskedCardNumber": "XXXX-XXXX-XXXX-4242",
      "cardType": "visa",
      "expirationMonth": 8,
      "expirationYear": 2028,
      "maskedBankAccountNumber": null,
      "bankName": null,
      "bankAccountType": null,
      "billingCountry": "US",
      "currentVault": "stripe_connect"
    },
    {
      "id": 10293999,
      "paymentType": "bank_account",
      "firstName": "Maya",
      "lastName": "Patel",
      "maskedCardNumber": null,
      "cardType": null,
      "expirationMonth": null,
      "expirationYear": null,
      "maskedBankAccountNumber": "XXXX6789",
      "bankName": "First Hudson Bank",
      "bankAccountType": "checking",
      "billingCountry": "US",
      "currentVault": "stripe_connect"
    }
  ]
}
```

Request (2):

```json
{
  "reference": "northwind-77"
}
```

Response (2):

```json
{
  "id": 41388120,
  "firstName": "Jonas",
  "lastName": "Berg",
  "email": "jonas@northwind.example",
  "ccEmails": null,
  "organization": "Northwind Freight",
  "reference": "northwind-77",
  "phone": null,
  "address": null,
  "address2": null,
  "city": null,
  "state": null,
  "zip": null,
  "country": "SE",
  "vatNumber": null,
  "taxExempt": false,
  "locale": null,
  "parentId": null,
  "createdAt": "2026-12-14T09:02:11-05:00",
  "updatedAt": "2026-12-14T09:02:11-05:00",
  "url": "https://acme.chargify.com/customers/41388120",
  "subscriptions": [
    {
      "id": 61837765,
      "state": "active",
      "reference": "sub-northwind-team",
      "customer": {
        "id": 41388120,
        "firstName": "Jonas",
        "lastName": "Berg",
        "email": "jonas@northwind.example",
        "organization": "Northwind Freight",
        "reference": "northwind-77"
      },
      "product": {
        "id": 6153350,
        "handle": "team-annual",
        "name": "Team (annual)"
      },
      "productPricePointId": 2104612,
      "productPriceInCents": 99000,
      "currency": "USD",
      "balanceInCents": 99000,
      "totalRevenueInCents": 0,
      "paymentCollectionMethod": "remittance",
      "currentPeriodStartedAt": "2026-12-20T09:15:00-05:00",
      "currentPeriodEndsAt": "2027-12-20T09:15:00-05:00",
      "nextAssessmentAt": "2027-12-20T09:15:00-05:00",
      "trialEndedAt": null,
      "activatedAt": "2026-12-20T09:15:01-05:00",
      "createdAt": "2026-12-20T09:15:00-05:00",
      "canceledAt": null,
      "cancelAtEndOfPeriod": false,
      "delayedCancelAt": null,
      "scheduledCancellationAt": null,
      "onHoldAt": null,
      "automaticallyResumeAt": null,
      "expiresAt": null,
      "nextProductId": null,
      "nextProductPricePointId": null,
      "couponCodes": [],
      "url": "https://acme.chargify.com/subscriptions/61837765"
    }
  ],
  "paymentProfiles": []
}
```

## saveCustomer

Creates or updates a customer. Fields left out are kept.

Request (1):

```json
{
  "reference": "northwind-77",
  "phone": "+46 8 555 0142",
  "ccEmails": "ap@northwind.example"
}
```

Response (1):

```json
{
  "created": false,
  "customer": {
    "id": 41388120,
    "firstName": "Jonas",
    "lastName": "Berg",
    "email": "jonas@northwind.example",
    "ccEmails": "ap@northwind.example",
    "organization": "Northwind Freight",
    "reference": "northwind-77",
    "phone": "+46 8 555 0142",
    "address": null,
    "address2": null,
    "city": null,
    "state": null,
    "zip": null,
    "country": "SE",
    "vatNumber": null,
    "taxExempt": false,
    "locale": null,
    "parentId": null,
    "createdAt": "2026-12-14T09:02:11-05:00",
    "updatedAt": "2026-12-20T09:50:00-05:00",
    "url": "https://acme.chargify.com/customers/41388120"
  }
}
```

Request (2):

```json
{
  "firstName": "Lena",
  "lastName": "Okafor",
  "email": "lena@kitepoint.example",
  "organization": "Kitepoint",
  "reference": "kitepoint-12"
}
```

Response (2):

```json
{
  "created": true,
  "customer": {
    "id": 41402233,
    "firstName": "Lena",
    "lastName": "Okafor",
    "email": "lena@kitepoint.example",
    "ccEmails": null,
    "organization": "Kitepoint",
    "reference": "kitepoint-12",
    "phone": null,
    "address": null,
    "address2": null,
    "city": null,
    "state": null,
    "zip": null,
    "country": null,
    "vatNumber": null,
    "taxExempt": false,
    "locale": null,
    "parentId": null,
    "createdAt": "2026-12-20T09:30:00-05:00",
    "updatedAt": "2026-12-20T09:30:00-05:00",
    "url": "https://acme.chargify.com/customers/41402233"
  }
}
```

Request (3):

```json
{
  "id": 41022871,
  "organization": "Brightlane Inc."
}
```

Response (3):

```json
{
  "created": false,
  "customer": {
    "id": 41022871,
    "firstName": "Maya",
    "lastName": "Patel",
    "email": "maya.patel@brightlane.io",
    "ccEmails": "billing@brightlane.io",
    "organization": "Brightlane Inc.",
    "reference": "brightlane-001",
    "phone": "+1 212 555 0187",
    "address": "88 Hudson Street",
    "address2": "Floor 4",
    "city": "New York",
    "state": "NY",
    "zip": "10013",
    "country": "US",
    "vatNumber": null,
    "taxExempt": false,
    "locale": "en-US",
    "parentId": null,
    "createdAt": "2025-06-02T10:14:22-04:00",
    "updatedAt": "2026-12-20T09:55:00-05:00",
    "url": "https://acme.chargify.com/customers/41022871"
  }
}
```

## findInvoices

Finds invoices, or reads one by uid with its lines and payments. Amounts are decimal strings.

Request (1):

```json
{
  "status": "open",
  "customerId": 41022871
}
```

Response (1):

```json
{
  "invoices": [
    {
      "uid": "inv_9kq3tz7wbx4m",
      "number": "2291",
      "status": "open",
      "issueDate": "2026-12-02",
      "dueDate": "2026-12-17",
      "paidDate": null,
      "subscriptionId": 61803398,
      "customerId": 41022871,
      "currency": "USD",
      "collectionMethod": "remittance",
      "productName": "Pro (monthly)",
      "subtotalAmount": "67.00",
      "discountAmount": "0.0",
      "taxAmount": "5.95",
      "totalAmount": "72.95",
      "creditAmount": "0.0",
      "paidAmount": "0.0",
      "refundAmount": "0.0",
      "dueAmount": "72.95",
      "publicUrl": "https://www.chargifypay.com/invoice/inv_9kq3tz7wbx4m?token=8v2mtk4wq9",
      "customer": {
        "firstName": "Maya",
        "lastName": "Patel",
        "organization": "Brightlane",
        "email": "maya.patel@brightlane.io"
      }
    }
  ],
  "nextPage": null
}
```

Request (2):

```json
{
  "uid": "inv_9kq3tz7wbx4m"
}
```

Response (2):

```json
{
  "invoices": [
    {
      "uid": "inv_9kq3tz7wbx4m",
      "number": "2291",
      "status": "open",
      "issueDate": "2026-12-02",
      "dueDate": "2026-12-17",
      "paidDate": null,
      "subscriptionId": 61803398,
      "customerId": 41022871,
      "currency": "USD",
      "collectionMethod": "remittance",
      "productName": "Pro (monthly)",
      "subtotalAmount": "67.00",
      "discountAmount": "0.0",
      "taxAmount": "5.95",
      "totalAmount": "72.95",
      "creditAmount": "0.0",
      "paidAmount": "0.0",
      "refundAmount": "0.0",
      "dueAmount": "72.95",
      "publicUrl": "https://www.chargifypay.com/invoice/inv_9kq3tz7wbx4m?token=8v2mtk4wq9",
      "customer": {
        "firstName": "Maya",
        "lastName": "Patel",
        "organization": "Brightlane",
        "email": "maya.patel@brightlane.io"
      },
      "lineItems": [
        {
          "title": "Pro (monthly)",
          "description": "Dec 2, 2026 - Jan 2, 2027",
          "quantity": "1.0",
          "unitPrice": "49.0",
          "subtotalAmount": "49.0",
          "discountAmount": "0.0",
          "taxAmount": "4.35",
          "totalAmount": "53.35",
          "periodRangeStart": "2026-12-02",
          "periodRangeEnd": "2027-01-02",
          "productId": 6153291,
          "componentId": null,
          "pricePointId": 2104475
        },
        {
          "title": "Seats",
          "description": "Dec 2, 2026 - Jan 2, 2027",
          "quantity": "12.0",
          "unitPrice": "1.5",
          "subtotalAmount": "18.0",
          "discountAmount": "0.0",
          "taxAmount": "1.6",
          "totalAmount": "19.6",
          "periodRangeStart": "2026-12-02",
          "periodRangeEnd": "2027-01-02",
          "productId": 6153291,
          "componentId": 1873301,
          "pricePointId": 2205001
        }
      ],
      "payments": []
    }
  ],
  "nextPage": null
}
```

Request (3):

```json
{
  "status": "paid",
  "since": "2026-12-01",
  "details": true,
  "sort": "totalAmount",
  "direction": "desc",
  "limit": 10
}
```

Response (3):

```json
{
  "invoices": [
    {
      "uid": "inv_9jx2wq4hzt7p",
      "number": "2288",
      "status": "paid",
      "issueDate": "2026-12-11",
      "dueDate": "2026-12-11",
      "paidDate": "2026-12-11",
      "subscriptionId": 61811402,
      "customerId": 41055502,
      "currency": "USD",
      "collectionMethod": "automatic",
      "productName": "Business (monthly)",
      "subtotalAmount": "99.0",
      "discountAmount": "0.0",
      "taxAmount": "8.79",
      "totalAmount": "107.79",
      "creditAmount": "0.0",
      "paidAmount": "107.79",
      "refundAmount": "0.0",
      "dueAmount": "0.0",
      "publicUrl": "https://www.chargifypay.com/invoice/inv_9jx2wq4hzt7p?token=c4n8pq2rx1",
      "customer": {
        "firstName": "Omar",
        "lastName": "Haddad",
        "organization": "Quillstack",
        "email": "omar@quillstack.example"
      },
      "lineItems": [
        {
          "title": "Business (monthly)",
          "description": "Dec 11, 2026 - Jan 11, 2027",
          "quantity": "1.0",
          "unitPrice": "99.0",
          "subtotalAmount": "99.0",
          "discountAmount": "0.0",
          "taxAmount": "8.79",
          "totalAmount": "107.79",
          "periodRangeStart": "2026-12-11",
          "periodRangeEnd": "2027-01-11",
          "productId": 6153302,
          "componentId": null,
          "pricePointId": 2104490
        }
      ],
      "payments": [
        {
          "transactionTime": "2026-12-11T05:00:12Z",
          "memo": "Omar Haddad - Business (monthly): Renewal payment",
          "originalAmount": "107.79",
          "appliedAmount": "107.79",
          "transactionId": 253028955,
          "prepayment": false,
          "method": "credit_card"
        }
      ]
    }
  ],
  "nextPage": null
}
```

## listCatalog

Lists the site and its catalog: products with their price points, components with theirs (custom, per-subscription prices are left out).

Request (1):

```json
{}
```

Response (1):

```json
{
  "site": {
    "id": 51288,
    "name": "Acme Analytics",
    "subdomain": "acme",
    "currency": "USD",
    "test": false,
    "defaultPaymentCollectionMethod": "automatic",
    "scheduleSubscriptionCancellationEnabled": true,
    "relationshipInvoicingEnabled": true
  },
  "products": [
    {
      "id": 6153291,
      "handle": "pro-monthly",
      "name": "Pro (monthly)",
      "description": "Pro (monthly) plan",
      "priceInCents": 4900,
      "interval": 1,
      "intervalUnit": "month",
      "defaultProductPricePointId": 2104475,
      "archivedAt": null,
      "family": {
        "id": 527890,
        "handle": "acme-analytics",
        "name": "Acme Analytics"
      },
      "pricePoints": [
        {
          "id": 2104475,
          "handle": "pro-monthly-default",
          "name": "Default",
          "type": "default",
          "priceInCents": 4900,
          "interval": 1,
          "intervalUnit": "month",
          "trialPriceInCents": 0,
          "trialInterval": 14,
          "trialIntervalUnit": "day",
          "initialChargeInCents": null,
          "archivedAt": null
        },
        {
          "id": 2104476,
          "handle": "pro-monthly-nonprofit",
          "name": "Nonprofit",
          "type": "catalog",
          "priceInCents": 2900,
          "interval": 1,
          "intervalUnit": "month",
          "trialPriceInCents": null,
          "trialInterval": null,
          "trialIntervalUnit": null,
          "initialChargeInCents": null,
          "archivedAt": null
        }
      ]
    },
    {
      "id": 6153302,
      "handle": "business-monthly",
      "name": "Business (monthly)",
      "description": "Business (monthly) plan",
      "priceInCents": 9900,
      "interval": 1,
      "intervalUnit": "month",
      "defaultProductPricePointId": 2104490,
      "archivedAt": null,
      "family": {
        "id": 527890,
        "handle": "acme-analytics",
        "name": "Acme Analytics"
      },
      "pricePoints": [
        {
          "id": 2104490,
          "handle": "business-monthly-default",
          "name": "Default",
          "type": "default",
          "priceInCents": 9900,
          "interval": 1,
          "intervalUnit": "month",
          "trialPriceInCents": null,
          "trialInterval": null,
          "trialIntervalUnit": null,
          "initialChargeInCents": null,
          "archivedAt": null
        }
      ]
    }
  ],
  "components": [
    {
      "id": 1873301,
      "handle": "seats",
      "name": "Seats",
      "kind": "quantity_based_component",
      "unitName": "seat",
      "pricingScheme": "per_unit",
      "unitPrice": "1.5",
      "productFamilyId": 527890,
      "productFamilyHandle": "acme-analytics",
      "defaultPricePointId": 2205001,
      "recurring": true,
      "archived": false,
      "pricePoints": [
        {
          "id": 2205001,
          "handle": "seats-standard",
          "name": "Standard",
          "type": "default",
          "default": true,
          "pricingScheme": "per_unit",
          "interval": null,
          "intervalUnit": null,
          "archivedAt": null,
          "prices": [
            {
              "startingQuantity": 1,
              "endingQuantity": null,
              "unitPrice": "1.5"
            }
          ]
        }
      ]
    },
    {
      "id": 1873355,
      "handle": "api-calls",
      "name": "API calls",
      "kind": "metered_component",
      "unitName": "call",
      "pricingScheme": "tiered",
      "unitPrice": null,
      "productFamilyId": 527890,
      "productFamilyHandle": "acme-analytics",
      "defaultPricePointId": 2205030,
      "recurring": false,
      "archived": false,
      "pricePoints": [
        {
          "id": 2205030,
          "handle": "api-calls-standard",
          "name": "Standard",
          "type": "default",
          "default": true,
          "pricingScheme": "tiered",
          "interval": null,
          "intervalUnit": null,
          "archivedAt": null,
          "prices": [
            {
              "startingQuantity": 1,
              "endingQuantity": 10000,
              "unitPrice": "0.0"
            },
            {
              "startingQuantity": 10001,
              "endingQuantity": null,
              "unitPrice": "0.005"
            }
          ]
        }
      ]
    }
  ],
  "truncated": false
}
```

Request (2):

```json
{
  "include": [
    "components"
  ],
  "includeArchived": true
}
```

Response (2):

```json
{
  "site": {
    "id": 51288,
    "name": "Acme Analytics",
    "subdomain": "acme",
    "currency": "USD",
    "test": false,
    "defaultPaymentCollectionMethod": "automatic",
    "scheduleSubscriptionCancellationEnabled": true,
    "relationshipInvoicingEnabled": true
  },
  "components": [
    {
      "id": 1873301,
      "handle": "seats",
      "name": "Seats",
      "kind": "quantity_based_component",
      "unitName": "seat",
      "pricingScheme": "per_unit",
      "unitPrice": "1.5",
      "productFamilyId": 527890,
      "productFamilyHandle": "acme-analytics",
      "defaultPricePointId": 2205001,
      "recurring": true,
      "archived": false,
      "pricePoints": [
        {
          "id": 2205001,
          "handle": "seats-standard",
          "name": "Standard",
          "type": "default",
          "default": true,
          "pricingScheme": "per_unit",
          "interval": null,
          "intervalUnit": null,
          "archivedAt": null,
          "prices": [
            {
              "startingQuantity": 1,
              "endingQuantity": null,
              "unitPrice": "1.5"
            }
          ]
        }
      ]
    },
    {
      "id": 1873355,
      "handle": "api-calls",
      "name": "API calls",
      "kind": "metered_component",
      "unitName": "call",
      "pricingScheme": "tiered",
      "unitPrice": null,
      "productFamilyId": 527890,
      "productFamilyHandle": "acme-analytics",
      "defaultPricePointId": 2205030,
      "recurring": false,
      "archived": false,
      "pricePoints": [
        {
          "id": 2205030,
          "handle": "api-calls-standard",
          "name": "Standard",
          "type": "default",
          "default": true,
          "pricingScheme": "tiered",
          "interval": null,
          "intervalUnit": null,
          "archivedAt": null,
          "prices": [
            {
              "startingQuantity": 1,
              "endingQuantity": 10000,
              "unitPrice": "0.0"
            },
            {
              "startingQuantity": 10001,
              "endingQuantity": null,
              "unitPrice": "0.005"
            }
          ]
        }
      ]
    },
    {
      "id": 1870010,
      "handle": "legacy-exports",
      "name": "Legacy exports",
      "kind": "on_off_component",
      "unitName": "on/off",
      "pricingScheme": null,
      "unitPrice": "10.0",
      "productFamilyId": 527890,
      "productFamilyHandle": "acme-analytics",
      "defaultPricePointId": 2200400,
      "recurring": false,
      "archived": true,
      "pricePoints": [
        {
          "id": 2200400,
          "handle": "legacy-exports-original",
          "name": "Original",
          "type": "default",
          "default": true,
          "pricingScheme": "per_unit",
          "interval": null,
          "intervalUnit": null,
          "archivedAt": "2026-04-01T09:00:00-04:00",
          "prices": [
            {
              "startingQuantity": 1,
              "endingQuantity": null,
              "unitPrice": "10.0"
            }
          ]
        }
      ]
    }
  ],
  "truncated": false
}
```

## recordUsage

Adds usage to a metered or prepaid component; it is billed at the next renewal. Each call adds: do not repeat one that succeeded.

Request (1):

```json
{
  "id": 61803398,
  "component": "api-calls",
  "quantity": 1250,
  "memo": "API calls 2026-12-19"
}
```

Response (1):

```json
{
  "usage": {
    "id": 138522957,
    "subscriptionId": 61803398,
    "componentId": 1873355,
    "componentHandle": "api-calls",
    "quantity": 1250,
    "memo": "API calls 2026-12-19",
    "pricePointId": 2205030,
    "createdAt": "2026-12-20T00:05:12-05:00"
  }
}
```

Request (2):

```json
{
  "reference": "sub-brightlane-pro",
  "component": 1873355,
  "quantity": -200,
  "memo": "Credit for duplicated import"
}
```

Response (2):

```json
{
  "usage": {
    "id": 138523004,
    "subscriptionId": 61803398,
    "componentId": 1873355,
    "componentHandle": "api-calls",
    "quantity": -200,
    "memo": "Credit for duplicated import",
    "pricePointId": 2205030,
    "createdAt": "2026-12-20T00:07:40-05:00"
  }
}
```
