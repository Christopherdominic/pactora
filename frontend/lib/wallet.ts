import {
  getNetworkDetails,
  isConnected as isFreighterConnected,
  requestAccess,
  signMessage as freighterSignMessage,
  signTransaction as freighterSignTransaction,
} from "@stellar/freighter-api";

export type WalletProvider = "freighter" | "lobstr";

export const WALLET_PROVIDER_KEY = "pactora-wallet-provider";

const STELLAR_NETWORK = "stellar";

export function saveWalletProvider(provider: WalletProvider) {
  localStorage.setItem(WALLET_PROVIDER_KEY, provider);
}

export function getSavedWalletProvider(): WalletProvider {
  return localStorage.getItem(WALLET_PROVIDER_KEY) === "lobstr" ? "lobstr" : "freighter";
}

export async function connectWallet(provider: WalletProvider) {
  if (provider === "freighter") {
    const connection = await withTimeout(
      isFreighterConnected(),
      "Freighter did not respond. Check that the extension is installed and enabled.",
      8_000,
    );
    if (connection.error) throw new Error(String(connection.error));
    if (!connection.isConnected) {
      throw new Error("Freighter was not detected. Install or enable the Freighter extension.");
    }

    const wallet = await withTimeout(
      requestAccess(),
      "Freighter did not respond to the account-access request.",
    );
    if (wallet.error) throw new Error(String(wallet.error));

    const network = await withTimeout(
      getNetworkDetails(),
      "Freighter did not return its active network.",
    );
    if (network.error) throw new Error(String(network.error));

    return { address: wallet.address, networkPassphrase: network.networkPassphrase };
  }

  const lobstr = await import("@lobstrco/signer-extension-api");
  const installed = await withTimeout(
    lobstr.isConnected(),
    "LOBSTR did not respond. Check that the LOBSTR signer extension is installed and enabled.",
    8_000,
  );
  if (!installed) {
    throw new Error(
      "LOBSTR was not detected. Install or enable the LOBSTR signer extension, then connect it to the LOBSTR mobile app.",
    );
  }

  const supportedNetworks = await lobstr.getSupportedNetworks();
  const stellar = supportedNetworks.find((entry) => entry.network === STELLAR_NETWORK);
  if (!stellar) {
    throw new Error("The installed LOBSTR signer extension does not support Stellar.");
  }
  if (!stellar.available) {
    throw new Error("LOBSTR's Stellar signing service is temporarily unavailable.");
  }
  if (stellar.broadcaster !== "dapp") {
    throw new Error("LOBSTR cannot return signed Stellar transactions to Pactora.");
  }
  if (!stellar.signTypes.includes("message") || !stellar.signTypes.includes("transaction")) {
    throw new Error(
      "Update the LOBSTR signer extension to enable Stellar message and transaction signing.",
    );
  }

  const wallet = await withTimeout(
    lobstr.getConnectedWallet({ network: lobstr.NETWORK.stellar }),
    "LOBSTR did not return a connected Stellar account.",
  );
  if (!wallet?.publicKey || wallet.network !== STELLAR_NETWORK) {
    throw new Error("Connect a Stellar account in the LOBSTR signer extension and try again.");
  }

  return { address: wallet.publicKey, networkPassphrase: undefined };
}

export async function signWalletMessage(
  provider: WalletProvider,
  message: string,
  address: string,
  expectedNetworkPassphrase?: string,
) {
  if (provider === "freighter") {
    if (!expectedNetworkPassphrase) {
      throw new Error("Pactora did not provide the configured Stellar network.");
    }
    const network = await withTimeout(
      getNetworkDetails(),
      "Freighter did not return its active network.",
    );
    if (network.error) throw new Error(String(network.error));
    if (network.networkPassphrase !== expectedNetworkPassphrase) {
      throw new Error("Freighter is connected to a different Stellar network than Pactora.");
    }

    const signed = await withTimeout(
      freighterSignMessage(message, { address, networkPassphrase: network.networkPassphrase }),
      "Freighter did not return the sign-in signature.",
    );
    if (signed.error) throw new Error(String(signed.error));
    if (!signed.signedMessage || signed.signerAddress !== address) {
      throw new Error("Freighter did not return a signature for the selected account.");
    }
    return typeof signed.signedMessage === "string"
      ? signed.signedMessage
      : signed.signedMessage.toString("base64");
  }

  const lobstr = await import("@lobstrco/signer-extension-api");
  const wallet = await withTimeout(
    lobstr.getConnectedWallet({ network: lobstr.NETWORK.stellar }),
    "LOBSTR did not return a connected Stellar account.",
  );
  if (!wallet || wallet.publicKey !== address || wallet.network !== STELLAR_NETWORK) {
    throw new Error("LOBSTR's active Stellar account does not match the signed-in account.");
  }
  const signed = await withTimeout(
    lobstr.signMessage(message, { network: lobstr.NETWORK.stellar }),
    "LOBSTR did not return the sign-in signature.",
  );
  if (!signed?.signedMessage || signed.signerAddress !== address) {
    throw new Error("LOBSTR did not return a signature for the selected account.");
  }
  return signed.signedMessage;
}

export async function signWalletTransaction(
  provider: WalletProvider,
  unsignedXdr: string,
  address: string,
  networkPassphrase: string,
) {
  if (provider === "freighter") {
    const wallet = await withTimeout(
      requestAccess(),
      "Freighter did not respond to the account-access request.",
    );
    if (wallet.error) throw new Error(String(wallet.error));
    if (wallet.address !== address) {
      throw new Error(
        "Freighter's active account does not match the signed-in wallet. Switch accounts and sign in again.",
      );
    }

    const signed = await withTimeout(
      freighterSignTransaction(unsignedXdr, { address, networkPassphrase }),
      "Freighter did not return a signed transaction.",
    );
    if (signed.error) throw new Error(String(signed.error));
    if (!signed.signedTxXdr) throw new Error("Freighter did not return a signed transaction.");
    if (signed.signerAddress && signed.signerAddress !== address) {
      throw new Error("Freighter signed with a different account than the signed-in wallet.");
    }
    return signed.signedTxXdr;
  }

  const lobstr = await import("@lobstrco/signer-extension-api");
  const wallet = await withTimeout(
    lobstr.getConnectedWallet({ network: lobstr.NETWORK.stellar }),
    "LOBSTR did not return a connected Stellar account.",
  );
  if (!wallet || wallet.publicKey !== address || wallet.network !== STELLAR_NETWORK) {
    throw new Error(
      "LOBSTR's active Stellar account does not match the signed-in wallet. Switch accounts and sign in again.",
    );
  }

  const signedXdr = await withTimeout(
    lobstr.signTransaction(unsignedXdr, { network: lobstr.NETWORK.stellar }),
    "LOBSTR did not return a signed transaction.",
  );
  if (!signedXdr) throw new Error("LOBSTR did not return a signed transaction.");
  return signedXdr;
}

async function withTimeout<T>(
  pending: Promise<T>,
  message: string,
  timeoutMs = 120_000,
): Promise<T> {
  let timeout: ReturnType<typeof setTimeout> | undefined;
  return Promise.race([
    pending,
    new Promise<T>((_, reject) => {
      timeout = setTimeout(() => reject(new Error(message)), timeoutMs);
    }),
  ]).finally(() => {
    if (timeout) clearTimeout(timeout);
  });
}
