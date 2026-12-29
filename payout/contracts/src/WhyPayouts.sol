// SPDX-License-Identifier: MIT
pragma solidity 0.8.34;

import {Ownable, Ownable2Step} from "@openzeppelin/contracts/access/Ownable2Step.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";
import {MerkleProof} from "@openzeppelin/contracts/utils/cryptography/MerkleProof.sol";

/// Pays the token to the wallets on a public list.
///
/// The list is worked out in public from the record keeper's count. Only its
/// fingerprint (a Merkle root) and its total are posted here. A new list waits
/// before it counts, and can be cancelled in that time. It names each wallet's
/// lifetime total; a claim pays that total minus what the wallet already got.
///
/// What limits a stolen poster key: the wait, and then the tokens held here. So
/// this contract should hold what wallets can claim now, and little more.
///
/// It cannot be upgraded and its limits cannot be changed.
contract WhyPayouts is Ownable2Step {
    using SafeERC20 for IERC20;

    struct List {
        bytes32 root;
        uint256 total;
    }

    /// Notice before the owner can take tokens back, and how long that stays open.
    uint256 public constant RECOVERY_NOTICE = 14 days;
    uint256 public constant RECOVERY_WINDOW = 14 days;

    IERC20 public immutable TOKEN;
    /// The start of week 0.
    uint256 public immutable START;
    /// By the end of week N no more than N times this can ever have been listed.
    uint256 public immutable MAX_PER_WEEK;
    /// How long a new list waits before it counts.
    uint256 public immutable WAIT;

    /// The last list that counts, and the one after it. Read them through
    /// `currentList` and `waitingList`, which know what time it is.
    List private active;
    List private next;

    /// May post a list and cancel a waiting one.
    address public poster;
    /// When `next` starts to count; 0 when there is none.
    uint64 private nextCountsFrom;
    /// Stops claims, and nothing else.
    bool public paused;
    /// May pause claims and cancel a waiting list.
    address public guardian;

    uint256 public claimedTotal;
    mapping(address account => uint256) public claimed;

    uint256 public recoveryAmount;
    /// 0 when no recovery is announced.
    uint256 public recoveryFrom;

    event ListPosted(bytes32 indexed root, uint256 total, uint256 countsFrom);
    event ListCancelled(bytes32 indexed root, address indexed by);
    event Claimed(address indexed account, uint256 amount, uint256 lifetimeTotal);
    event PausedSet(bool paused, address indexed by);
    event PosterSet(address indexed poster);
    event GuardianSet(address indexed guardian);
    event RecoveryAnnounced(uint256 amount, uint256 from);
    event RecoveryCancelled();
    event Recovered(uint256 amount);

    error BadSetup();
    error NotAllowed();
    error ListWaiting();
    error NoListWaiting();
    error EmptyRoot();
    error TotalFell(uint256 total, uint256 atLeast);
    error AboveCeiling(uint256 total, uint256 ceiling);
    error ClaimsPaused();
    error NotOnTheList();
    error NothingToClaim();
    error AboveListTotal();
    error NoRecoveryDue();

    constructor(
        IERC20 token,
        address owner_,
        address poster_,
        address guardian_,
        uint256 start,
        uint256 maxPerWeek,
        uint256 wait
    ) Ownable(owner_) {
        if (
            address(token).code.length == 0 || poster_ == address(0) || guardian_ == address(0) || poster_ == guardian_
                || poster_ == owner_ || guardian_ == owner_ || start + 365 days < block.timestamp
                || start > block.timestamp + 365 days || maxPerWeek == 0 || maxPerWeek > token.totalSupply()
                || wait < 3 days || wait > 30 days
        ) revert BadSetup();
        TOKEN = token;
        START = start;
        MAX_PER_WEEK = maxPerWeek;
        WAIT = wait;
        poster = poster_;
        guardian = guardian_;
        emit PosterSet(poster_);
        emit GuardianSet(guardian_);
    }

    // ---------------------------------------------------------------- the list

    /// The list that counts now.
    function currentList() public view returns (bytes32 root, uint256 total) {
        List storage list = _nextCounts() ? next : active;
        return (list.root, list.total);
    }

    /// The list that is still waiting; all zero when there is none.
    function waitingList() external view returns (bytes32 root, uint256 total, uint256 countsFrom) {
        if (nextCountsFrom != 0 && !_nextCounts()) return (next.root, next.total, nextCountsFrom);
    }

    /// The most a list posted now may add up to.
    function ceiling() public view returns (uint256) {
        return block.timestamp < START ? 0 : (block.timestamp - START) / 1 weeks * MAX_PER_WEEK;
    }

    function postRoot(bytes32 root, uint256 total) external {
        if (msg.sender != poster) revert NotAllowed();
        _promote();
        if (nextCountsFrom != 0) revert ListWaiting();
        if (root == 0) revert EmptyRoot();
        if (total < active.total) revert TotalFell(total, active.total);
        if (total > ceiling()) revert AboveCeiling(total, ceiling());
        next = List(root, total);
        // forge-lint: disable-next-line(unsafe-typecast) A date fits easily.
        nextCountsFrom = uint64(block.timestamp + WAIT);
        emit ListPosted(root, total, nextCountsFrom);
    }

    /// Only while it waits. A list that counts is stopped with `pause` and
    /// replaced by the next one, whose total must not be lower. After a wrong
    /// list the next total is raised by a published extra; see the README.
    function cancelWaiting() external {
        if (msg.sender != poster && msg.sender != guardian && msg.sender != owner()) revert NotAllowed();
        _promote();
        if (nextCountsFrom == 0) revert NoListWaiting();
        _dropWaiting();
    }

    function _nextCounts() private view returns (bool) {
        return nextCountsFrom != 0 && block.timestamp >= nextCountsFrom;
    }

    function _promote() private {
        if (_nextCounts()) {
            active = next;
            nextCountsFrom = 0;
        }
    }

    function _dropWaiting() private {
        nextCountsFrom = 0;
        emit ListCancelled(next.root, msg.sender);
    }

    // ------------------------------------------------------------------ claims

    /// Anyone may send this for any wallet; the tokens only ever go to `account`.
    function claim(address account, uint256 lifetimeTotal, bytes32[] calldata proof) external returns (uint256 amount) {
        if (paused) revert ClaimsPaused();
        (bytes32 root, uint256 total) = currentList();
        if (!MerkleProof.verifyCalldata(proof, root, leafOf(account, lifetimeTotal))) revert NotOnTheList();
        uint256 before = claimed[account];
        if (lifetimeTotal <= before) revert NothingToClaim();
        amount = lifetimeTotal - before;
        uint256 paidOut = claimedTotal + amount;
        if (paidOut > total) revert AboveListTotal();
        claimedTotal = paidOut;
        claimed[account] = lifetimeTotal;
        emit Claimed(account, amount, lifetimeTotal);
        TOKEN.safeTransfer(account, amount);
    }

    /// One line of the list. Chain and contract are part of it, so a list made
    /// for another chain or another contract is worthless here.
    function leafOf(address account, uint256 lifetimeTotal) public view returns (bytes32) {
        return keccak256(bytes.concat(keccak256(abi.encode(block.chainid, address(this), account, lifetimeTotal))));
    }

    // -------------------------------------------------------------------- keys

    function pause() external {
        if (msg.sender != guardian && msg.sender != owner()) revert NotAllowed();
        paused = true;
        emit PausedSet(true, msg.sender);
    }

    /// Look at both lists before calling this: a waiting list keeps its date
    /// during a pause.
    function unpause() external onlyOwner {
        paused = false;
        emit PausedSet(false, msg.sender);
    }

    /// Also drops a list that is still waiting, in case the old key was stolen.
    /// The zero address switches posting off.
    function setPoster(address poster_) external onlyOwner {
        if (poster_ == guardian && poster_ != address(0)) revert BadSetup();
        _promote();
        if (nextCountsFrom != 0) _dropWaiting();
        poster = poster_;
        emit PosterSet(poster_);
    }

    function setGuardian(address guardian_) external onlyOwner {
        if (guardian_ == poster && guardian_ != address(0)) revert BadSetup();
        guardian = guardian_;
        emit GuardianSet(guardian_);
    }

    /// Nobody could replace a stolen key or lift a pause without an owner.
    function renounceOwnership() public pure override {
        revert NotAllowed();
    }

    // ---------------------------------------------------------------- recovery

    /// For moving to a new contract, or after too much was sent here. Everyone
    /// sees it 14 days ahead, and the tokens can only go to the owner.
    function announceRecovery(uint256 amount) external onlyOwner {
        recoveryAmount = amount;
        recoveryFrom = block.timestamp + RECOVERY_NOTICE;
        emit RecoveryAnnounced(amount, recoveryFrom);
    }

    function cancelRecovery() external onlyOwner {
        recoveryFrom = 0;
        emit RecoveryCancelled();
    }

    function recover() external onlyOwner {
        uint256 from = recoveryFrom;
        if (from == 0 || block.timestamp < from || block.timestamp > from + RECOVERY_WINDOW) revert NoRecoveryDue();
        recoveryFrom = 0;
        uint256 held = TOKEN.balanceOf(address(this));
        uint256 amount = recoveryAmount < held ? recoveryAmount : held;
        emit Recovered(amount);
        TOKEN.safeTransfer(owner(), amount);
    }
}
